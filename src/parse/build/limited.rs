//! Counts the levels and the values of a text while it's read, for a caller who limits either of them.
//!
//! The parser stops at the first bracket that's too deep and at the first value over the limit. So a text that was
//! crafted to be expensive costs no more than copying it and reading what the caller allows. Only a parse with a limit
//! goes through this, and one without a limit doesn't pay for it. If only the depth is limited, the values aren't
//! counted either, which saves that work too.

#![expect(
    clippy::inline_always,
    reason = "there are several copies of the parser core, and a call for each node would take as long as reading it"
)]

use crate::{
    document::Decoded,
    inline_text::Text,
    kind::Container,
    memory::NoMemory,
    parse::build::{Build, Innermost, Refusal},
};

/// Counts the values that start, if the caller limits them.
pub(in crate::parse) trait CountValues {
    /// Counts one more value. Fails if none is left.
    fn count(&mut self) -> Result<(), Refusal>;
}

/// Counts nothing, because the caller has set no limit on values.
pub(in crate::parse) struct Uncounted;

impl CountValues for Uncounted {
    #[inline(always)]
    fn count(&mut self) -> Result<(), Refusal> {
        Ok(())
    }
}

/// The number of values that may still start.
pub(in crate::parse) struct ValuesLeft(pub(in crate::parse) usize);

impl CountValues for ValuesLeft {
    #[inline(always)]
    fn count(&mut self) -> Result<(), Refusal> {
        self.0 = self.0.checked_sub(1).ok_or(Refusal::ValueLimit)?;
        Ok(())
    }
}

/// A [`Build`] that passes everything on to another one, up to a limited number of levels and values.
pub(in crate::parse) struct Limited<B, C> {
    /// The one that everything is passed on to.
    build: B,
    /// The number of levels that may still be opened.
    levels: usize,
    /// Counts the values that may still start.
    values: C,
}

impl<B, C> Limited<B, C> {
    /// Creates a [`Build`] that passes everything on to `build`, as long as there are no more than `levels` levels and
    /// no more values than `values` has left.
    pub(in crate::parse) fn new(build: B, levels: usize, values: C) -> Limited<B, C> {
        Limited { build, levels, values }
    }

    /// Returns the one that everything was passed on to, and what has counted the values.
    pub(in crate::parse) fn into_parts(self) -> (B, C) {
        (self.build, self.values)
    }
}

impl<B: Build, C: CountValues> Build for Limited<B, C> {
    #[inline(always)]
    fn start_value(&mut self) -> Result<(), Refusal> {
        self.values.count()?;
        self.build.start_value()
    }

    #[inline(always)]
    fn null(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.null(start, end)
    }

    #[inline(always)]
    fn bool(&mut self, bool: bool, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.bool(bool, start, end)
    }

    #[inline(always)]
    fn number(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.number(text, start, end)
    }

    #[inline(always)]
    fn string(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.string(text, start, end)
    }

    #[inline(always)]
    fn escaped_string(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.escaped_string(decoded, start, end)
    }

    #[inline(always)]
    fn key(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.key(text, start, end)
    }

    #[inline(always)]
    fn escaped_key(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.build.escaped_key(decoded, start, end)
    }

    #[inline(always)]
    fn open(&mut self, innermost: &mut Innermost, container: Container, start: usize) -> Result<(), Refusal> {
        self.levels = self.levels.checked_sub(1).ok_or(Refusal::DepthLimit)?;
        self.build.open(innermost, container, start)
    }

    #[inline(always)]
    fn close(&mut self, innermost: &mut Innermost, end: usize) -> Result<(), NoMemory> {
        self.levels += 1;
        self.build.close(innermost, end)
    }

    #[inline(always)]
    fn take_decoded(&mut self) -> Option<Decoded> {
        self.build.take_decoded()
    }

    #[inline(always)]
    fn put_decoded(&mut self, decoded: Decoded) {
        self.build.put_decoded(decoded);
    }
}
