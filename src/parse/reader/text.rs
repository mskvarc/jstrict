//! The text of a [`Reader`](crate::Reader), and the copy of it that the tokens are read from.

use crate::{
    memory::NoMemory,
    parse::{
        fault::{Fault, FaultKind},
        limits::Limits,
        padded::{CopiedText, PaddedText},
        read,
    },
};
use simdutf8::basic;

/// A text that is read token by token.
pub(in crate::parse) struct ReaderText<'a> {
    /// What the caller passed.
    bytes: &'a [u8],
    /// The part of it that can be read, with zero bytes after it.
    text: CopiedText<'a>,
    /// What's wrong right after `text`, if that isn't all of the bytes.
    end: Option<Fault>,
}

impl<'a> ReaderText<'a> {
    /// The whole of `text`, or as much of it as `limits` allow.
    #[inline]
    pub(in crate::parse) fn new(text: &'a str, limits: Limits) -> ReaderText<'a> {
        if text.len() > limits.longest as usize {
            return ReaderText::cut(text.as_bytes(), limits);
        }
        ReaderText::copied(text.as_bytes(), text, None)
    }

    /// The bytes up to the first that aren't UTF-8, or as many of them as `limits` allow.
    pub(in crate::parse) fn from_bytes(bytes: &'a [u8], limits: Limits) -> ReaderText<'a> {
        match basic::from_utf8(bytes) {
            Ok(text) => ReaderText::new(text, limits),
            Err(_) => ReaderText::cut(bytes, limits),
        }
    }

    /// The bytes up to the first that can't be read.
    #[cold]
    #[inline(never)]
    fn cut(bytes: &'a [u8], limits: Limits) -> ReaderText<'a> {
        let (text, fault) = read::readable_start(bytes, limits);
        ReaderText::copied(bytes, text, Some(fault))
    }

    /// Copies `text`, the part of `bytes` that can be read, which `end` follows. If there's no memory for the copy, that
    /// is the fault, and nothing can be read.
    #[inline]
    fn copied(bytes: &'a [u8], text: &'a str, end: Option<Fault>) -> ReaderText<'a> {
        match CopiedText::new(text) {
            Ok(text) => ReaderText { bytes, text, end },
            Err(NoMemory) => ReaderText {
                bytes,
                text: CopiedText::default(),
                end: Some(Fault::new(FaultKind::NoMemory, 0)),
            },
        }
    }

    /// Returns the bytes that the caller passed.
    pub(super) fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the part that can be read.
    #[inline]
    pub(super) fn text(&self) -> &'a str {
        self.text.text()
    }

    /// Returns what's wrong right after the part that can be read, or `None` if that's everything.
    pub(super) fn end(&self) -> Option<Fault> {
        self.end
    }

    /// Lends the copy to the parser.
    #[inline]
    pub(super) fn lend(&self) -> PaddedText<'_> {
        self.text.lend()
    }
}
