//! Writes the nodes of a text while it's being read.
//!
//! [`TableBuilder`] has no stack, so no text is too deep for it. While a container is open, its node holds the number
//! of the container around it and the children it has so far, in the fields for what is only known at its end.

use crate::{
    document::{
        decoded::Decoded,
        lookup::DOCUMENT_INDEXED_FROM,
        table::{Node, NodeKind, Table, narrow},
    },
    kind::Container,
    memory::{self, NoMemory},
    span::Span,
};
use alloc::vec::Vec;
use core::mem;

/// The number of text bytes per node in the initial capacity. If a text has more nodes than that, the list grows.
const BYTES_PER_NODE: usize = 7;

/// A table that's still being written.
pub(crate) struct TableBuilder {
    /// The nodes so far.
    nodes: Vec<Node>,
    /// The decoded strings so far.
    decoded: Decoded,
    /// The nodes of the objects so far that have at least [`DOCUMENT_INDEXED_FROM`] members.
    large: Vec<u32>,
}

impl TableBuilder {
    /// Creates an empty table for a text of `length` bytes.
    ///
    /// The capacity it asks for is a guess that can be far too large, so the allocation may well be refused. In that
    /// case the list grows from its first node on.
    pub(crate) fn new(length: usize) -> TableBuilder {
        TableBuilder {
            nodes: memory::list(length / BYTES_PER_NODE + 8).unwrap_or_default(),
            decoded: Decoded::default(),
            large: Vec::new(),
        }
    }

    /// Adds a node. `link` is the number of its decoded string, or 0.
    #[inline]
    pub(crate) fn add(&mut self, kind: NodeKind, link: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        memory::push(&mut self.nodes, Node::new(kind, link, start, end))
    }

    /// Adds a container whose bracket is at `start`, and returns the number of its node. `around` is the number of the
    /// container that it's in, or [`NONE`](crate::document::NONE), and `children` is how many children that one has,
    /// counting this one.
    #[inline]
    pub(crate) fn open_container(&mut self, container: Container, around: u32, children: u32, start: usize) -> Result<u32, NoMemory> {
        if let Some(around) = self.nodes.get_mut(around as usize) {
            around.end = children;
        }
        let node = narrow(self.nodes.len());
        self.add(container.into(), around, start, start)?;
        Ok(node)
    }

    /// Closes the container `node`, which has `children` children and ends at `end`. Returns the container around it,
    /// with its number and the children it has so far, or `None` if there isn't one.
    #[inline]
    pub(crate) fn close_container(&mut self, node: u32, children: u32, end: usize) -> Result<Option<(Container, u32, u32)>, NoMemory> {
        let next = narrow(self.nodes.len());
        let Some(closed) = self.nodes.get_mut(node as usize) else {
            return Ok(None);
        };
        closed.set_children(children);
        closed.end = narrow(end);
        let around = mem::replace(&mut closed.link, next);
        if closed.has_at_least(DOCUMENT_INDEXED_FROM) {
            self.note_large(node)?;
        }
        let outer = self.nodes.get(around as usize);
        Ok(outer.and_then(|outer| Some((outer.container()?, around, outer.end))))
    }

    /// Returns the list that strings with an escape are decoded into.
    #[inline]
    pub(crate) fn decoded_strings(&mut self) -> &mut Decoded {
        &mut self.decoded
    }

    /// Returns the table, once every container is closed, and the numbers of the objects that need an index.
    pub(crate) fn finish(self) -> (Table, Vec<u32>) {
        let table = Table {
            nodes: self.nodes,
            decoded: self.decoded,
        };
        (table, self.large)
    }

    /// Remembers the container `closed`, which has many children, if it's an object. Kept out of line because it's
    /// rare.
    #[cold]
    #[inline(never)]
    fn note_large(&mut self, closed: u32) -> Result<(), NoMemory> {
        match self.nodes.get(closed as usize).and_then(|node| node.container()) {
            Some(Container::Object) => memory::push(&mut self.large, closed),
            Some(Container::Array) | None => Ok(()),
        }
    }

    /// Returns the innermost container that's still open, and the span of its bracket.
    pub(crate) fn innermost(&self) -> Option<(Container, Span)> {
        let (_, node) = self.last_open()?;
        let start = node.span().start();
        Some((node.container()?, Span::new(start, start + 1)))
    }

    /// Returns the number of the last node if that is a key whose value hasn't come yet, and otherwise the number of
    /// the innermost container that's still open.
    pub(super) fn unfinished(&self) -> Option<u32> {
        match self.nodes.last().map(|node| node.kind())? {
            NodeKind::Key | NodeKind::EscapedKey => Some(narrow(self.nodes.len() - 1)),
            NodeKind::Null
            | NodeKind::False
            | NodeKind::True
            | NodeKind::Number
            | NodeKind::String
            | NodeKind::EscapedString
            | NodeKind::Array
            | NodeKind::Object => self.last_open().map(|(number, _)| number),
        }
    }

    /// Returns the number of the last node.
    pub(super) fn last(&self) -> Option<u32> {
        self.nodes.len().checked_sub(1).map(narrow)
    }

    /// Whether the text `source` ends with a number or a literal and has nothing after it.
    ///
    /// Neither of the two has a closing character, so whatever comes directly after one can belong to it.
    pub(crate) fn ends_with_a_word(&self, source: &str) -> bool {
        self.nodes.last().is_some_and(|node| match node.kind() {
            NodeKind::Null | NodeKind::False | NodeKind::True | NodeKind::Number => node.span().end() == source.len(),
            NodeKind::Key | NodeKind::EscapedKey | NodeKind::String | NodeKind::EscapedString | NodeKind::Array | NodeKind::Object => false,
        })
    }

    /// Returns the innermost container that's still open, as its number and its node.
    fn last_open(&self) -> Option<(u32, Node)> {
        let mut numbered = self.nodes.iter().enumerate().rev();
        numbered.find_map(|(number, node)| {
            let number = narrow(number);
            node.is_open(number).then_some((number, *node))
        })
    }

    /// Returns the table of a text with a fault in it. A container that's still open is ended after the last node, and
    /// its number of children is never set.
    #[cold]
    #[inline(never)]
    pub(crate) fn cut_off(mut self) -> Table {
        let next = narrow(self.nodes.len());
        for (node, number) in self.nodes.iter_mut().zip(0..) {
            if node.is_open(number) {
                node.link = next;
            }
        }
        let (table, _) = self.finish();
        table
    }
}
