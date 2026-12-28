//! Writes the nodes of a text while it's being read.
//!
//! [`TableBuilder`] has no stack, so no text is too deep for it. While a container is open, its node holds the number
//! of the container around it and the children it has so far, in the fields for what is only known at its end.

#[cfg(test)]
mod tests;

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

/// The part of a long text, in bytes, whose nodes get space up front. How many nodes it has then tells how much space the
/// rest needs, so only this first list is copied when it has to grow.
const SAMPLE: usize = 1 << 16;

/// A table that's still being written.
pub(crate) struct TableBuilder {
    /// The nodes so far.
    nodes: Vec<Node>,
    /// The decoded strings so far.
    decoded: Decoded,
    /// The nodes of the objects so far that have at least [`DOCUMENT_INDEXED_FROM`] members.
    large: Vec<u32>,
    /// The length of the text, or of the part that the list gets space for at once.
    length: usize,
    /// How many nodes there were when the list grew last, and how much of the text had been read.
    grown: (usize, usize),
}

impl TableBuilder {
    /// Creates an empty table for a text of `length` bytes.
    ///
    /// The capacity it asks for is a guess that can be far too large, so the allocation may well be refused. In that
    /// case the list grows from its first node on.
    pub(crate) fn new(length: usize) -> TableBuilder {
        TableBuilder {
            nodes: memory::list(length.min(SAMPLE) / BYTES_PER_NODE + 8).unwrap_or_default(),
            length,
            grown: (0, 0),
            decoded: Decoded::default(),
            large: Vec::new(),
        }
    }

    /// Adds a node. `link` is the number of its decoded string, or 0.
    #[inline]
    pub(crate) fn add(&mut self, kind: NodeKind, link: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        if self.nodes.len() == self.nodes.capacity() {
            self.make_room(start)?;
        }
        self.nodes.push(Node::new(kind, link, start, end));
        Ok(())
    }

    /// Makes space for the nodes of the rest of the text, of which `read` bytes have been read.
    ///
    /// It assumes that the rest has as many nodes for each byte as the part since the list grew last, plus an eighth. If
    /// that's too little, this happens again. Each time the list grows by an eighth at least, so all the copies together
    /// take linear time.
    #[cold]
    #[inline(never)]
    fn make_room(&mut self, read: usize) -> Result<(), NoMemory> {
        let nodes = self.nodes.len();
        let (nodes_before, read_before) = mem::replace(&mut self.grown, (nodes, read));
        let (new, passed) = (nodes - nodes_before, read.saturating_sub(read_before).max(1));
        let rest = self.length.saturating_sub(read);
        let expected = (new as u64).saturating_mul(rest as u64) / passed as u64;
        let expected = usize::try_from(expected.saturating_add(expected / 8)).unwrap_or(usize::MAX);
        let least = nodes / 8 + 8;
        // Behind the length that it was given, the list knows nothing about the rest and doubles.
        let more = if rest == 0 { nodes } else { expected.min(rest) };
        self.nodes.try_reserve_exact(more.max(least)).or_else(|_| self.nodes.try_reserve_exact(least))?;
        Ok(())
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
