//! Copies the texts of a value, into themselves or into the block.

use crate::{
    block::ALIGN,
    inline_text::{InlineText, Text},
    memory::NoMemory,
    value::{
        Member,
        ValueBuilder,
        builder::stack::{copy, distance},
    },
};
use core::ptr::NonNull;

impl ValueBuilder<'_> {
    /// Copies a text, into itself or into the block.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every text, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(super) fn text(&mut self, text: Text<'_>, read: usize) -> Result<InlineText, NoMemory> {
        match InlineText::short(text) {
            Some(short) => Ok(short),
            None => self.long_text(text.as_str(), read),
        }
    }

    /// Copies a text that isn't short into the block.
    #[expect(unsafe_code, reason = "a long text lies in the block")]
    #[expect(
        clippy::inline_always,
        reason = "as a call it would get a reference to the builder, and every field of it would go through memory for each text"
    )]
    #[inline(always)]
    pub(super) fn long_text(&mut self, text: &str, read: usize) -> Result<InlineText, NoMemory> {
        let size = text.len().checked_next_multiple_of(ALIGN).ok_or(NoMemory)?;
        if !self.is_in_block {
            self.reserve(size, read)?;
        } else if distance(self.top, self.limit) < size {
            // The value that the text is for comes right after it.
            self.grow(size.saturating_add(size_of::<Member>()), read)?;
        }
        let place = self.arena.take_end(size);
        if self.is_in_block {
            self.limit = place;
        }
        // SAFETY: the free space has at least that many bytes behind the parts in it, and nobody refers to them yet.
        unsafe { copy(text.as_ptr(), place, text.len()) };
        let place = NonNull::new(place).ok_or(NoMemory)?;
        // SAFETY: these are the bytes of a `str` that isn't short. They stay for as long as the block, of which each text in
        // a value is an owner or a part.
        Ok(unsafe { InlineText::long(place, text.len(), self.arena.block()) })
    }
}
