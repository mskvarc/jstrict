//! Builds a value while its text is read.
//!
//! A value doesn't need the nodes of a document, so they are never written. The parser core is the same for both, so
//! both accept the same texts.

#![expect(
    clippy::inline_always,
    reason = "there are several copies of the parser core, and a call for each value would spill its registers"
)]

use crate::{
    document::Decoded,
    inline_text::Text,
    kind::Container,
    memory::NoMemory,
    parse::build::{Build, Innermost, Refusal},
    value::{Room, Value, ValueBuilder},
};
use core::mem;

/// A value that's being built from a text.
pub(in crate::parse) struct ValueOfText<'a> {
    /// The string with an escape that was read last, until the value has its own copy.
    decoded: Decoded,
    /// What has been built so far.
    value: ValueBuilder<'a>,
}

impl<'a> ValueOfText<'a> {
    /// Starts building the value of `text`.
    pub(in crate::parse) fn new(text: &[u8], room: &'a mut Room) -> ValueOfText<'a> {
        ValueOfText {
            decoded: Decoded::default(),
            value: ValueBuilder::for_text(text, room),
        }
    }

    /// Returns the value once the whole text has been read. By then the parser has always handed one over. If there's
    /// none all the same, this fails, so that no other value takes its place.
    pub(in crate::parse) fn finish(self) -> Result<Value, NoMemory> {
        self.value.finish().ok_or(NoMemory)
    }
}

impl Build for ValueOfText<'_> {
    #[inline(always)]
    fn null(&mut self, _start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.null(end)
    }

    #[inline(always)]
    fn bool(&mut self, bool: bool, _start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.bool(bool, end)
    }

    #[inline(always)]
    fn number(&mut self, text: Text<'_>, _start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.number(text, end)
    }

    #[inline(always)]
    fn string(&mut self, text: Text<'_>, _start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.string(text, end)
    }

    #[inline]
    fn escaped_string(&mut self, decoded: u32, _start: usize, end: usize) -> Result<(), NoMemory> {
        let text = self.decoded.get(decoded).ok_or(NoMemory)?;
        self.value.string(Text::Alone(text), end)?;
        self.decoded.clear();
        Ok(())
    }

    #[inline(always)]
    fn key(&mut self, text: Text<'_>, _start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.key(text, end)
    }

    #[inline]
    fn escaped_key(&mut self, decoded: u32, _start: usize, end: usize) -> Result<(), NoMemory> {
        let text = self.decoded.get(decoded).ok_or(NoMemory)?;
        self.value.key(Text::Alone(text), end)?;
        self.decoded.clear();
        Ok(())
    }

    #[inline(always)]
    fn open(&mut self, innermost: &mut Innermost, container: Container, start: usize) -> Result<(), Refusal> {
        innermost.enter(Some(container), 0);
        self.value.open(container, start)?;
        Ok(())
    }

    #[inline(always)]
    fn close(&mut self, innermost: &mut Innermost, end: usize) -> Result<(), NoMemory> {
        self.value.close(end)?;
        // The number of children is only used in messages. All that's known about it here is that one child has just
        // ended.
        innermost.enter(self.value.innermost(), 1);
        Ok(())
    }

    #[inline]
    fn take_decoded(&mut self) -> Option<Decoded> {
        Some(mem::take(&mut self.decoded))
    }

    #[inline]
    fn put_decoded(&mut self, decoded: Decoded) {
        self.decoded = decoded;
    }
}
