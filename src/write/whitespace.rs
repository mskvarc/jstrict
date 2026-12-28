//! The whitespace between the tokens of the written JSON.

use crate::write::{buffer::Buffer, representation::Representation};
use core::fmt;

/// What a layout puts between the tokens. The writer is compiled once for each layout.
pub(super) trait Whitespace: Copy {
    /// Adds what comes before an item or a key that's inside `level` containers. That's `before`, which is either the
    /// bracket of the innermost container or a comma, and then the start of a line if the layout has lines.
    fn line<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, before: u8, level: usize) -> Result<Buffer<'r>, fmt::Error>;

    /// Adds what comes before a member, as [`Whitespace::line`] does, its key and the colon.
    #[inline]
    fn member<'r, 'a, S: Representation<'a>>(
        self,
        buffer: Buffer<'r>,
        out: &mut dyn fmt::Write,
        before: u8,
        level: usize,
        key: S::Key,
    ) -> Result<Buffer<'r>, fmt::Error> {
        let buffer = self.line(buffer, out, before, level)?;
        let buffer = S::add_key(key, buffer, out)?;
        self.colon(buffer, out)
    }

    /// Adds the colon after a key.
    fn colon<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error>;

    /// Adds the bracket after the last item or member of a container that's inside `level` others.
    fn close<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, bracket: u8, level: usize) -> Result<Buffer<'r>, fmt::Error>;
}

/// No whitespace at all.
#[derive(Clone, Copy)]
pub(super) struct Nothing;

impl Whitespace for Nothing {
    #[inline]
    fn line<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, before: u8, _: usize) -> Result<Buffer<'r>, fmt::Error> {
        buffer.ascii(out, [before])
    }

    #[inline]
    fn member<'r, 'a, S: Representation<'a>>(
        self,
        buffer: Buffer<'r>,
        out: &mut dyn fmt::Write,
        before: u8,
        _: usize,
        key: S::Key,
    ) -> Result<Buffer<'r>, fmt::Error> {
        S::add_member(before, key, buffer, out)
    }

    #[inline]
    fn colon<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        buffer.ascii(out, *b":")
    }

    #[inline]
    fn close<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, bracket: u8, _: usize) -> Result<Buffer<'r>, fmt::Error> {
        buffer.ascii(out, [bracket])
    }
}

/// A line for each item and member, and a space after each colon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lines {
    /// The character to indent with, a space or a tab.
    pub(super) with: u8,
    /// How many of those characters there are per level.
    pub(super) width: u8,
}

impl Whitespace for Lines {
    #[inline]
    fn line<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, before: u8, level: usize) -> Result<Buffer<'r>, fmt::Error> {
        let buffer = buffer.ascii(out, [before, b'\n'])?;
        buffer.fill(out, self.with, level.saturating_mul(self.width.into()))
    }

    #[inline]
    fn colon<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write) -> Result<Buffer<'r>, fmt::Error> {
        buffer.ascii(out, *b": ")
    }

    #[inline]
    fn close<'r>(self, buffer: Buffer<'r>, out: &mut dyn fmt::Write, bracket: u8, level: usize) -> Result<Buffer<'r>, fmt::Error> {
        let buffer = buffer.ascii(out, *b"\n")?;
        let buffer = buffer.fill(out, self.with, level.saturating_mul(self.width.into()))?;
        buffer.ascii(out, [bracket])
    }
}
