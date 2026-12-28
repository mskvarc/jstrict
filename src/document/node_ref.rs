//! A value or a key of a document.

use crate::{
    document::{Document, Node, children::Children},
    location::Location,
    span::Span,
};

/// A node of a document, identified by its number.
///
/// Every number comes from the document's own node table, and a document never changes, so there's always a node for
/// it.
#[derive(Clone, Copy)]
pub(crate) struct NodeRef<'a> {
    /// The document.
    document: &'a Document,
    /// The number of the node in the table.
    number: u32,
    /// Lets an enum around this struct fit into two words.
    _spare: Spare,
}

/// A byte that is always zero.
///
/// An enum with a [`NodeRef`] in one variant can mark its other variants with the other values of this byte. Without
/// it, a [`ValueRef`](crate::ValueRef) would take three words.
#[derive(Clone, Copy)]
#[repr(u8)]
enum Spare {
    /// Zero.
    Zero,
}

impl<'a> NodeRef<'a> {
    /// Refers to the node `number` of `document`.
    #[inline]
    pub(crate) const fn new(document: &'a Document, number: u32) -> NodeRef<'a> {
        NodeRef {
            document,
            number,
            _spare: Spare::Zero,
        }
    }

    /// Returns the document.
    #[inline]
    pub(crate) fn document(self) -> &'a Document {
        self.document
    }

    /// Returns the number of the node.
    #[inline]
    pub(crate) fn number(self) -> u32 {
        self.number
    }

    /// Returns the value of the member whose key this is. It's the node right after the key.
    #[inline]
    pub(crate) fn value_of_key(self) -> NodeRef<'a> {
        NodeRef::new(self.document, self.number + 1)
    }

    /// Returns the node itself.
    #[inline]
    pub(crate) fn node(self) -> Node {
        let node = self.document.table.node(self.number);
        debug_assert!(node.is_some(), "the document has no node {}", self.number);
        node.unwrap_or(Node::NULL)
    }

    /// Returns the text of a key, without its quotation marks and with its escapes decoded. `self` has to be a key.
    #[inline]
    pub(crate) fn key_text(self) -> &'a str {
        self.document.table.key(&self.document.source, self.node())
    }

    /// Returns the bytes that it takes up in the source.
    pub(crate) fn span(self) -> Span {
        self.node().span()
    }

    /// Returns its line and column in the source.
    pub(crate) fn location(self) -> Location {
        self.document.location(self.span())
    }

    /// Returns the number of items of an array, or of members of an object.
    #[inline]
    pub(crate) fn len(self) -> usize {
        let children = self.document.table.children(self.number);
        debug_assert!(children.is_some(), "the document has no node {}", self.number);
        children.unwrap_or_default()
    }

    /// Returns both the direct children of an array or an object and what [`len`](NodeRef::len) returns, after a single
    /// look at the node.
    #[inline]
    pub(crate) fn children_and_len(self) -> (Children, usize) {
        let node = self.node();
        let length = self.document.table.children_of(node, self.number);
        (Children::of(node, self.number), length)
    }

    /// Whether an array or an object is empty.
    #[inline]
    pub(crate) fn is_empty(self) -> bool {
        self.node().is_empty(self.number)
    }
}
