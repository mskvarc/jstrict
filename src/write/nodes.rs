//! The nodes of a document, in the form the writer goes through them.

use crate::{
    document::{Children, Document, Node, NodeKind, NodeRef},
    write::{
        buffer::Buffer,
        representation::{Open, Representation},
    },
};
use core::fmt;

/// A value or a key of a document, together with its node.
///
/// The writer looks at the node several times, and a [`NodeRef`] would read it from the table each time.
#[derive(Clone, Copy)]
pub(super) struct Numbered<'a> {
    /// The document.
    document: &'a Document,
    /// The number of the node.
    number: u32,
    /// The node.
    node: Node,
}

impl<'a> Numbered<'a> {
    /// Loads the value or the key that `node` refers to.
    #[inline]
    pub(super) fn new(node: NodeRef<'a>) -> Numbered<'a> {
        Numbered {
            document: node.document(),
            number: node.number(),
            node: node.node(),
        }
    }

    /// Returns the direct children of this node.
    #[inline]
    fn children(self) -> Nodes<'a> {
        let (next, end) = Children::of(self.node, self.number).ends();
        Nodes {
            document: self.document,
            next,
            end,
        }
    }

    /// Adds a string that has an escape in the source. It's written from its decoded text, because the source may
    /// escape a character that doesn't need it, or escape it differently.
    #[cold]
    fn add_decoded<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        buffer.string(out, self.document.text(self.node))
    }
}

impl<'a> Representation<'a> for Numbered<'a> {
    type Items = Nodes<'a>;
    type Key = Numbered<'a>;
    type Members = Pairs<'a>;

    #[inline]
    fn container(self) -> Option<Open<'a, Numbered<'a>>> {
        match self.node.kind() {
            NodeKind::Array => Some(Open::Array(self.children())),
            NodeKind::Object => Some(Open::Object(Pairs(self.children()))),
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

    #[inline]
    fn add<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        match self.node.kind() {
            NodeKind::Null | NodeKind::False | NodeKind::True | NodeKind::Number | NodeKind::String | NodeKind::Key => {
                buffer.part(out, self.document.source(), self.node.span().range())
            }
            NodeKind::EscapedString | NodeKind::EscapedKey => self.add_decoded(buffer, out),
            NodeKind::Array | NodeKind::Object => Ok(buffer),
        }
    }

    #[inline]
    fn add_key<'r>(key: Numbered<'a>, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        key.add(buffer, out)
    }
}

/// The remaining nodes of a container, in few bytes, because the writer has a list of these.
pub(super) struct Nodes<'a> {
    /// The document.
    document: &'a Document,
    /// The number of the next one.
    next: u32,
    /// The number of the node after the container.
    end: u32,
}

impl<'a> Iterator for Nodes<'a> {
    type Item = Numbered<'a>;

    #[inline]
    fn next(&mut self) -> Option<Numbered<'a>> {
        let mut left = Children::between(self.next, self.end);
        let (number, node) = left.next_child(self.document.table())?;
        (self.next, _) = left.ends();
        Some(Numbered {
            document: self.document,
            number,
            node,
        })
    }
}

/// The remaining members of an object, each as the node of its key and the node of its value.
pub(super) struct Pairs<'a>(Nodes<'a>);

impl<'a> Iterator for Pairs<'a> {
    type Item = (Numbered<'a>, Numbered<'a>);

    #[inline]
    fn next(&mut self) -> Option<(Numbered<'a>, Numbered<'a>)> {
        Some((self.0.next()?, self.0.next()?))
    }
}
