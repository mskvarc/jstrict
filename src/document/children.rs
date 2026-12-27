//! A walk over the direct children of a container.

use crate::document::table::{Node, Table};

/// The direct children of a container that a walk hasn't reached yet.
#[derive(Clone, Copy)]
pub(crate) struct Children {
    /// The number of the next child, or `end` if there are none left.
    next: u32,
    /// The number of the node after the container.
    end: u32,
}

impl Children {
    /// Returns the children of `container`, whose number is `number`.
    #[inline]
    pub(crate) fn of(container: Node, number: u32) -> Children {
        Children {
            next: number + 1,
            end: container.after(number),
        }
    }

    /// Returns the next child with its number, and steps over everything in it. An object yields a key and then its
    /// value.
    #[inline]
    pub(crate) fn next_child(&mut self, table: &Table) -> Option<(u32, Node)> {
        let number = Some(self.next).filter(|&next| next < self.end)?;
        let node = table.node(number)?;
        self.next = node.after(number);
        Some((number, node))
    }

    /// Returns the number of the next key of an object, and steps over its value too.
    #[inline]
    pub(crate) fn next_key(&mut self, table: &Table) -> Option<u32> {
        let key = Some(self.next).filter(|&next| next < self.end)?;
        // If the text breaks off after a key, there's no value for it.
        self.next = table.after(key + 1).unwrap_or(self.end);
        Some(key)
    }
}
