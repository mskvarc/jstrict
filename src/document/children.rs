//! A walk over the direct children of a container.

use crate::document::table::{Node, Table, narrow};

/// The direct children of a container that a walk hasn't reached yet.
///
/// The two numbers are `usize`, because the compiler puts two `u32` into one register, and takes them apart again for
/// each step.
#[derive(Clone, Copy)]
pub(crate) struct Children {
    /// The number of the next child, or `end` if there are none left.
    next: usize,
    /// The number of the node after the container.
    end: usize,
}

impl Children {
    /// Returns the children of `container`, whose number is `number`.
    #[inline]
    pub(crate) fn of(container: Node, number: u32) -> Children {
        Children {
            next: number as usize + 1,
            end: container.after(number) as usize,
        }
    }

    /// Returns the children from the one with the number `next` up to the node `end`.
    #[inline]
    pub(crate) fn between(next: u32, end: u32) -> Children {
        Children {
            next: next as usize,
            end: end as usize,
        }
    }

    /// Returns the numbers of the next child and of the node after the container, for whoever keeps many of these.
    #[inline]
    pub(crate) fn ends(self) -> (u32, u32) {
        (narrow(self.next), narrow(self.end))
    }

    /// Returns the next child with its number, and steps over everything in it. An object yields a key and then its
    /// value.
    #[inline]
    pub(crate) fn next_child(&mut self, table: &Table) -> Option<(u32, Node)> {
        let number = self.next_number()?;
        let node = table.node(number)?;
        self.next = node.after(number) as usize;
        Some((number, node))
    }

    /// Returns the number of the next key of an object, and steps over its value too.
    #[inline]
    pub(crate) fn next_key(&mut self, table: &Table) -> Option<u32> {
        let key = self.next_number()?;
        // If the text breaks off after a key, there's no value for it.
        self.next = table.after(key + 1).map_or(self.end, |next| next as usize);
        Some(key)
    }

    /// Returns the number of the next child.
    #[inline]
    fn next_number(self) -> Option<u32> {
        (self.next < self.end).then(|| narrow(self.next))
    }
}
