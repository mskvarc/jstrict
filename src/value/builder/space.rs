//! Space for the parts of the container that is being filled, in the block and in the stack.

use crate::{
    block::Beside,
    memory::NoMemory,
    value::{
        ValueBuilder,
        builder::stack::{copy, distance},
        list::FRONT,
    },
};

impl ValueBuilder<'_> {
    /// Makes sure that the block has at least `size` bytes of free space in one piece.
    #[inline]
    pub(super) fn reserve(&mut self, size: usize, read: usize) -> Result<(), NoMemory> {
        if self.arena.room() < size { self.add_piece(size, read) } else { Ok(()) }
    }

    /// Adds a piece with at least `size` bytes of free space to the block.
    #[cold]
    #[inline(never)]
    fn add_piece(&mut self, size: usize, read: usize) -> Result<(), NoMemory> {
        let waiting = self.waiting();
        self.arena.add_piece(size, Beside { moving: 0, waiting }, read)
    }

    /// Returns how many bytes the parts of the containers around the innermost one have so far.
    #[inline]
    pub(super) fn waiting(&self) -> usize {
        distance(self.stack.base(), if self.is_in_block { self.rest } else { self.start })
    }

    /// Makes room for `needed` more bytes behind the last part.
    #[expect(unsafe_code, reason = "parts move without a drop")]
    #[cold]
    #[inline(never)]
    pub(super) fn grow(&mut self, needed: usize, read: usize) -> Result<(), NoMemory> {
        let length = distance(self.start, self.top);
        if !self.is_in_block {
            let (all, before) = (distance(self.stack.base(), self.top), distance(self.stack.base(), self.start));
            self.stack.grow(all, needed)?;
            self.start = self.stack.base().wrapping_add(before);
            self.top = self.stack.base().wrapping_add(all);
            self.limit = self.stack.end();
            return Ok(());
        }
        // The parts so far move to a larger piece of the block, with room for as many again, so that the time stays linear. If
        // the text is the same everywhere, it gets room for all the others. With little memory left it gets less.
        let least = length.saturating_add(self.arena.growth(length, read)).saturating_add(needed + FRONT);
        if self.arena.enlarge(least, length + FRONT, read)? {
            self.start = self.arena.start().wrapping_add(FRONT);
            self.top = self.start.wrapping_add(length);
            self.limit = self.arena.end();
            return Ok(());
        }
        let waiting = self.waiting();
        self.arena.add_piece(least, Beside { moving: length, waiting }, read)?;
        let start = self.arena.start().wrapping_add(FRONT);
        // SAFETY: the parts were written by `append`, and the new piece has room for them.
        unsafe { copy(self.start, start, length) };
        self.start = start;
        self.top = start.wrapping_add(length);
        self.limit = self.arena.end();
        Ok(())
    }

    /// Moves the parts of the innermost container from the block to the stack.
    #[expect(unsafe_code, reason = "parts move without a drop")]
    #[inline]
    pub(super) fn leave_block(&mut self) -> Result<(), NoMemory> {
        let length = distance(self.start, self.top);
        if distance(self.rest, self.stack.end()) < length {
            let all = distance(self.stack.base(), self.rest);
            self.stack.grow(all, length)?;
            self.rest = self.stack.base().wrapping_add(all);
        }
        // SAFETY: the parts were written by `append`, and the stack has room for them behind its end.
        unsafe { copy(self.start, self.rest, length) };
        self.start = self.rest;
        self.top = self.rest.wrapping_add(length);
        self.limit = self.stack.end();
        self.is_in_block = false;
        Ok(())
    }
}
