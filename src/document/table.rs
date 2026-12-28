//! The nodes of a parsed text.
//!
//! [`Table`] has one node of 16 bytes for each value and each key, in the order of the text. An array is its own node
//! followed by the nodes of its items. An object is its own node followed by the members, each of them the node of the
//! key and then the nodes of the value. So the first node is the whole text. The node of a container also says where
//! the next value after it is, which makes it possible to skip everything inside in one step.
//!
//! A node has no text. It says where its text is in the source or, for a string with escapes, which of the decoded
//! strings it is.

mod group;

pub(crate) use crate::document::table::group::NodeGroup;

use crate::{
    document::{children::Children, decoded::Decoded, part::part},
    kind::{Container, Kind},
    span::Span,
};
use alloc::vec::Vec;
use core::{iter, ops::Range};

/// The number of the node for the whole text.
pub(crate) const ROOT: u32 = 0;

/// Used in place of a number for the container around the outermost value. A text has at most `u32::MAX` bytes and no
/// more nodes than bytes, and nodes are numbered from 0, so no node has this number.
pub(crate) const NONE: u32 = u32::MAX;

/// How many of the lowest bits of [`Node::head`] hold the kind.
const KIND_BITS: u32 = 4;

/// Masks the bits of [`Node::head`] that hold the kind.
const KIND_MASK: u32 = (1 << KIND_BITS) - 1;

/// The number of children from which on a node no longer says how many there are.
const MANY: u32 = u32::MAX >> KIND_BITS;

/// What a node represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum NodeKind {
    /// The literal `null`.
    Null,
    /// The literal `false`.
    False,
    /// The literal `true`.
    True,
    /// A number.
    Number,
    /// A string without an escape, whose text is in the source.
    String,
    /// A string with an escape.
    EscapedString,
    /// The key of a member without an escape, whose text is in the source.
    Key,
    /// The key of a member with an escape.
    EscapedKey,
    /// An array.
    Array,
    /// An object.
    Object,
}

impl From<Container> for NodeKind {
    #[inline]
    fn from(container: Container) -> NodeKind {
        match container {
            Container::Array => NodeKind::Array,
            Container::Object => NodeKind::Object,
        }
    }
}

impl From<NodeKind> for Kind {
    #[inline]
    fn from(kind: NodeKind) -> Kind {
        match kind {
            NodeKind::Null => Kind::Null,
            NodeKind::False | NodeKind::True => Kind::Bool,
            NodeKind::Number => Kind::Number,
            NodeKind::String | NodeKind::EscapedString | NodeKind::Key | NodeKind::EscapedKey => Kind::String,
            NodeKind::Array => Kind::Array,
            NodeKind::Object => Kind::Object,
        }
    }
}

/// A value or a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    /// The kind in the lowest [`KIND_BITS`] bits, and above them the number of children of a container, or [`MANY`].
    ///
    /// Both are in one number so that the parser can write them with a single store.
    head: u32,
    /// For a container, the number of the node after everything in it, or the number of the container around it while
    /// it's still open. For a string or a key with an escape, the number of its decoded text. Otherwise 0.
    pub(super) link: u32,
    /// The offset of its first byte in the source.
    pub(crate) start: u32,
    /// The offset past its last byte. For a container that's still open, the number of children it has so far.
    pub(crate) end: u32,
}

impl Node {
    /// The node of a `null` at the start of a text.
    pub(super) const NULL: Node = Node {
        head: NodeKind::Null as u32,
        link: 0,
        start: 0,
        end: 0,
    };

    /// Creates a node without children.
    #[inline]
    pub(super) fn new(kind: NodeKind, link: u32, start: usize, end: usize) -> Node {
        Node {
            head: kind as u32,
            link,
            start: narrow(start),
            end: narrow(end),
        }
    }

    /// Returns the kind of the node.
    #[inline]
    pub(crate) fn kind(self) -> NodeKind {
        let kind = self.head & KIND_MASK;
        debug_assert!(kind <= NodeKind::Object as u32, "no kind has the number {kind}");
        match kind {
            0 => NodeKind::Null,
            1 => NodeKind::False,
            2 => NodeKind::True,
            3 => NodeKind::Number,
            4 => NodeKind::String,
            5 => NodeKind::EscapedString,
            6 => NodeKind::Key,
            7 => NodeKind::EscapedKey,
            8 => NodeKind::Array,
            _ => NodeKind::Object,
        }
    }

    /// Returns which container it is, or `None` if it isn't an array or an object.
    #[inline]
    pub(crate) fn container(self) -> Option<Container> {
        match self.kind() {
            NodeKind::Array => Some(Container::Array),
            NodeKind::Object => Some(Container::Object),
            NodeKind::Null
            | NodeKind::False
            | NodeKind::True
            | NodeKind::Number
            | NodeKind::String
            | NodeKind::EscapedString
            | NodeKind::Key
            | NodeKind::EscapedKey => None,
        }
    }

    /// Whether it's a key.
    #[inline]
    pub(crate) fn is_key(self) -> bool {
        let kind = self.head & KIND_MASK;
        kind == NodeKind::Key as u32 || kind == NodeKind::EscapedKey as u32
    }

    /// Whether it is an array or an object.
    #[inline]
    pub(crate) fn is_container(self) -> bool {
        self.head & KIND_MASK >= NodeKind::Array as u32
    }

    /// Whether it's an empty array or object, where `number` is the number of this node.
    ///
    /// This combines numbers because `&&` would keep the compiler from looking at several nodes at once in a loop.
    #[inline]
    pub(crate) fn is_empty(self, number: u32) -> bool {
        u32::from(self.is_container()) & u32::from(self.link == number + 1) != 0
    }

    /// Whether it's a string or a key with an escape.
    #[inline]
    pub(crate) fn has_escape(self) -> bool {
        let kind = self.head & KIND_MASK;
        kind == NodeKind::EscapedString as u32 || kind == NodeKind::EscapedKey as u32
    }

    /// Whether both nodes have the same kind and, for containers, the same number of children. From [`MANY`] children
    /// on a node doesn't say how many there are, and the answer is `false`.
    #[inline]
    pub(crate) fn is_like(self, other: Node) -> bool {
        self.head == other.head && self.head >> KIND_BITS < MANY
    }

    /// Returns the bytes that it takes up in the source.
    pub(crate) fn span(self) -> Span {
        Span::new(self.start as usize, self.end as usize)
    }

    /// Returns the number of the node that comes after this one and everything in it. `node` is the number of this one.
    #[inline]
    pub(crate) fn after(self, node: u32) -> u32 {
        match self.kind() {
            NodeKind::Array | NodeKind::Object => self.link,
            NodeKind::Null
            | NodeKind::False
            | NodeKind::True
            | NodeKind::Number
            | NodeKind::String
            | NodeKind::EscapedString
            | NodeKind::Key
            | NodeKind::EscapedKey => node + 1,
        }
    }

    /// Whether it's a container with at least `children` children, for a number above 0. The number of children is
    /// above the kind in the same word, and it's 0 for everything that isn't a container, so one comparison is enough.
    #[inline]
    pub(super) fn has_at_least(self, children: u32) -> bool {
        self.head >= children << KIND_BITS
    }

    /// Whether it's a container that hasn't been closed yet, where `number` is the number of this node. A closed
    /// container links to a later node, and an open one to the container around it.
    pub(super) fn is_open(self, number: u32) -> bool {
        self.is_container() && (self.link < number || self.link == NONE)
    }

    /// Sets the number of children of a container.
    #[inline]
    pub(super) fn set_children(&mut self, children: u32) {
        self.head |= children.min(MANY) << KIND_BITS;
    }

    /// Returns the number of children, or `None` if there are too many for the node to say.
    #[inline]
    pub(super) fn children(self) -> Option<u32> {
        Some(self.head >> KIND_BITS).filter(|&children| children < MANY)
    }
}

/// Returns the range from `start` to `end` without the quotation mark at each end.
#[inline]
pub(crate) fn unquoted(start: usize, end: usize) -> Range<usize> {
    start + 1..end - 1
}

/// Converts an offset in a text, or a count of nodes or strings, to the `u32` that a node stores.
///
/// It keeps the low four bytes, and the others are always zero. The limits of the parser are `u32` numbers, so it never
/// reads a text with more bytes than a `u32` can count, and a text has no more nodes or strings than bytes.
#[inline]
pub(super) fn narrow(count: usize) -> u32 {
    debug_assert!(u32::try_from(count).is_ok(), "{count} is past the longest text");
    let [b0, b1, b2, b3, ..] = count.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// The nodes of a text, and the strings that can't be taken from the source as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Table {
    /// The nodes in the order of the text.
    pub(super) nodes: Vec<Node>,
    /// The text of each string and key with an escape.
    pub(super) decoded: Decoded,
}

impl Table {
    /// Returns the node with this number.
    #[inline]
    pub(crate) fn node(&self, node: u32) -> Option<Node> {
        self.nodes.get(node as usize).copied()
    }

    /// Returns the number of the node that comes after `node` and everything in it.
    #[inline]
    pub(crate) fn after(&self, node: u32) -> Option<u32> {
        Some(self.node(node)?.after(node))
    }

    /// Returns the node `root` and everything in it, each with its number.
    pub(crate) fn subtree(&self, root: u32) -> impl Iterator<Item = (u32, Node)> {
        (root..).zip(self.nodes(root).iter().copied())
    }

    /// Returns the keys of an object in order, each with its number.
    #[inline]
    pub(crate) fn keys(&self, object: u32) -> impl Iterator<Item = (u32, Node)> {
        let mut members = self.node(object).map(|node| Children::of(node, object));
        iter::from_fn(move || {
            let key = members.as_mut()?.next_key(self)?;
            Some((key, self.node(key)?))
        })
    }

    /// Returns the text of a key, or an empty text for any other node. `source` is the text that was parsed.
    #[expect(unsafe_code, reason = "the range of a key is a part of the source")]
    #[inline]
    pub(crate) fn key<'a>(&'a self, source: &'a str, key: Node) -> &'a str {
        match key.kind() {
            // SAFETY: whoever has a table has it together with the text that it was built from, and the parser writes the node
            // of a key when it has read the whole key.
            NodeKind::Key => unsafe { part(source, unquoted(key.start as usize, key.end as usize)) },
            NodeKind::EscapedKey => self.decoded(key.link),
            NodeKind::Null
            | NodeKind::False
            | NodeKind::True
            | NodeKind::Number
            | NodeKind::String
            | NodeKind::EscapedString
            | NodeKind::Array
            | NodeKind::Object => {
                debug_assert!(false, "{key:?} is no key");
                ""
            }
        }
    }

    /// Returns the number of items of an array, or of members of an object. This takes one step, or one for each child
    /// from [`MANY`] children on.
    #[inline]
    pub(crate) fn children(&self, node: u32) -> Option<usize> {
        let found = self.node(node)?;
        Some(self.children_of(found, node))
    }

    /// Like [`children`](Table::children), for a node that's known.
    #[inline]
    pub(crate) fn children_of(&self, found: Node, node: u32) -> usize {
        found.children().map_or_else(|| self.count_children(node), |children| children as usize)
    }

    /// Counts the children of a node that has more than it can say.
    #[cold]
    #[inline(never)]
    fn count_children(&self, node: u32) -> usize {
        let found = self.node(node).unwrap_or(Node::NULL);
        let mut children = Children::of(found, node);
        let nodes = iter::from_fn(|| children.next_child(self)).count();
        if found.kind() == NodeKind::Object { nodes / 2 } else { nodes }
    }

    /// Returns the node `root` and everything in it.
    #[inline]
    pub(crate) fn nodes(&self, root: u32) -> &[Node] {
        let end = self.after(root).unwrap_or(root);
        self.nodes.get(root as usize..end as usize).unwrap_or_default()
    }

    /// Returns the text of a string, a key or a number, or `None` for any other node. `source` is the text that was
    /// parsed.
    #[expect(unsafe_code, reason = "the ranges of these nodes are parts of the source")]
    #[inline]
    pub(crate) fn text<'a>(&'a self, source: &'a str, node: Node) -> Option<&'a str> {
        let (start, end) = (node.start as usize, node.end as usize);
        match node.kind() {
            // SAFETY: whoever has a table has it together with the text that it was built from, and the parser writes the node
            // of a number when it has read the whole number.
            NodeKind::Number => Some(unsafe { part(source, start..end) }),
            // SAFETY: the same holds for a string and a key.
            NodeKind::String | NodeKind::Key => Some(unsafe { part(source, unquoted(start, end)) }),
            NodeKind::EscapedString | NodeKind::EscapedKey => Some(self.decoded(node.link)),
            NodeKind::Null | NodeKind::False | NodeKind::True | NodeKind::Array | NodeKind::Object => None,
        }
    }

    /// Returns the text of a string or a key, or an empty text for any other node. `source` is the text that was parsed.
    #[expect(unsafe_code, reason = "the ranges of these nodes are parts of the source")]
    #[inline]
    pub(crate) fn string<'a>(&'a self, source: &'a str, node: Node) -> &'a str {
        debug_assert!(node.is_text(), "{node:?} is no string and no key");
        if !node.is_text() {
            return "";
        }
        if node.is_odd() {
            return self.decoded(node.link);
        }
        // SAFETY: whoever has a table has it together with the text that it was built from, and the parser writes the node
        // of a string or a key when it has read the whole of it.
        unsafe { part(source, unquoted(node.start as usize, node.end as usize)) }
    }

    /// Returns one of the decoded strings, by its number.
    #[inline(never)]
    fn decoded(&self, string: u32) -> &str {
        let text = self.decoded.get(string);
        debug_assert!(text.is_some(), "there is no decoded string {string}");
        text.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
