//! A stack that rarely needs an allocation.

use alloc::vec::Vec;

/// How many items fit without an allocation. The writer has one for each level, and few documents have more.
const FEW: usize = 8;

/// A list where items are added and removed at the end.
pub(super) struct Stack<T> {
    /// The first items.
    first: [Option<T>; FEW],
    /// The items after those.
    more: Vec<T>,
    /// The number of items.
    len: usize,
}

impl<T> Stack<T> {
    /// Creates an empty stack.
    pub(super) fn new() -> Stack<T> {
        Stack {
            first: [const { None }; FEW],
            more: Vec::new(),
            len: 0,
        }
    }

    /// Returns the number of items.
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// Adds an item at the end.
    #[inline]
    pub(super) fn push(&mut self, item: T) {
        match self.first.get_mut(self.len) {
            Some(slot) => *slot = Some(item),
            None => self.more.push(item),
        }
        self.len += 1;
    }

    /// Removes the last item and returns it.
    #[inline]
    pub(super) fn pop(&mut self) -> Option<T> {
        self.len = self.len.checked_sub(1)?;
        match self.first.get_mut(self.len) {
            Some(slot) => slot.take(),
            None => self.more.pop(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::write::stack::{FEW, Stack};

    #[test]
    fn the_last_item_comes_first_on_both_sides_of_the_few() {
        for most in [0, 1, FEW - 1, FEW, FEW + 1, 3 * FEW] {
            let mut stack = Stack::new();
            for _ in 0..2 {
                for item in 0..most {
                    assert_eq!(stack.len(), item);
                    stack.push(item);
                }
                for item in (0..most).rev() {
                    assert_eq!(stack.pop(), Some(item));
                }
                assert_eq!((stack.pop(), stack.len()), (None, 0));
            }
        }
    }
}
