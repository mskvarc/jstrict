//! The nodes of a text while it's being read.

#[cfg(test)]
mod tests;

use crate::{
    document::table::Node,
    memory::{self, NoMemory},
};
use alloc::vec::Vec;
use core::mem;

/// The number of text bytes per node in the initial capacity. If a text has more nodes than that, the list grows.
const BYTES_PER_NODE: usize = 7;

/// The part of a long text, in bytes, whose nodes get space up front. How many nodes it has then tells how much space the
/// rest needs, so only this first list is copied when it has to grow.
const SAMPLE: usize = 1 << 16;

/// A list of nodes that the parser adds to.
///
/// It's a `Vec` whose three words stay in registers while the parser runs. The compiler only does that if no function
/// that it doesn't inline gets a reference to the list. `Vec::push` calls one to grow. Here the list is moved there and
/// back.
#[derive(Default)]
pub(super) struct NodeList {
    /// The nodes so far.
    nodes: Vec<Node>,
    /// The length of the text, or of the part that the list gets space for at once.
    length: usize,
    /// How many nodes there were when the list grew last, and how much of the text had been read.
    grown: (usize, usize),
}

impl NodeList {
    /// Creates an empty list for a text of `length` bytes. If there's no memory for the nodes that such a text usually
    /// has, the list has no space at first.
    #[inline]
    pub(super) fn for_text(length: usize) -> NodeList {
        NodeList {
            nodes: memory::list(length.min(SAMPLE) / BYTES_PER_NODE + 8).unwrap_or_default(),
            length,
            grown: (0, 0),
        }
    }

    /// Adds a node, before which `read` bytes of the text have been read. Fails if there's no memory for it.
    #[expect(unsafe_code, reason = "the safe way to add a node hands a reference to the list to another function")]
    #[expect(clippy::inline_always, reason = "it keeps the list in registers, and that is what the list is for")]
    #[inline(always)]
    pub(super) fn push(&mut self, node: Node, read: usize) -> Result<(), NoMemory> {
        let length = self.nodes.len();
        if length == self.nodes.capacity() {
            let (list, has_room) = mem::take(self).with_more_room(read);
            *self = list;
            has_room?;
        }
        let room = self.nodes.spare_capacity_mut().first_mut().ok_or(NoMemory)?;
        room.write(node);
        // SAFETY: the first element of the spare capacity has just been written.
        unsafe { self.nodes.set_len(length + 1) };
        Ok(())
    }

    /// Makes space for the nodes of the rest of the text, of which `read` bytes have been read. If there's no memory for
    /// them, the list comes back as it was.
    ///
    /// It assumes that the rest has as many nodes for each byte as the part since the list grew last, plus an eighth. If
    /// that's too little, this happens again. Each time the list grows by an eighth at least, so all the copies together
    /// take linear time.
    #[cold]
    #[inline(never)]
    fn with_more_room(mut self, read: usize) -> (NodeList, Result<(), NoMemory>) {
        let nodes = self.nodes.len();
        let (nodes_before, read_before) = mem::replace(&mut self.grown, (nodes, read));
        let (new, passed) = (nodes - nodes_before, read.saturating_sub(read_before).max(1));
        let rest = self.length.saturating_sub(read);
        let expected = (new as u64).saturating_mul(rest as u64) / passed as u64;
        let expected = usize::try_from(expected.saturating_add(expected / 8)).unwrap_or(usize::MAX);
        let least = nodes / 8 + 8;
        // Behind the length that it was given, the list knows nothing about the rest and doubles.
        let more = if rest == 0 { nodes } else { expected.min(rest) };
        let grown = self.nodes.try_reserve_exact(more.max(least)).or_else(|_| self.nodes.try_reserve_exact(least));
        (self, grown.map_err(NoMemory::from))
    }

    /// Returns the nodes so far.
    #[inline]
    pub(super) fn as_slice(&self) -> &[Node] {
        &self.nodes
    }

    /// Returns the nodes so far, to change them.
    #[inline]
    pub(super) fn as_mut_slice(&mut self) -> &mut [Node] {
        &mut self.nodes
    }

    /// Returns the nodes as an ordinary list.
    pub(super) fn into_vec(self) -> Vec<Node> {
        self.nodes
    }
}
