//! Reads a text that has no fault.
//!
//! Most texts have none, so for those everything happens in one function for each level: the copy, the check of UTF-8,
//! the parse, and what is built from it. Calls between the steps would take longer than the steps themselves if the text
//! is short.
//!
//! Nothing here can say what is wrong with a text. The answer is `None` if it has a fault, if it's past a limit, and if
//! there's no memory. Then `read` takes the text again from its start and finds out.
//!
//! Without optimization each copy of the parser core takes tens of kilobytes of the stack. So a function has only one
//! copy, for one kind of [`Bounds`], and it has returned before another one is called.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    document::{Document, LargeObject, Table, TableBuilder},
    parse::{
        build::{Build, Check, CountValues, Limited, Uncounted, ValueOfText, ValuesLeft},
        duplicates,
        fault::Fault,
        limits::Limits,
        padded::{Padded, PaddedText, StackRoom, Utf8},
        parser,
    },
    scan::{
        at_best_level,
        level::{Level, Task},
    },
    value::{Room, Value},
};
use alloc::vec::Vec;
use core::mem::ManuallyDrop;

/// Reads a text into a document.
#[inline]
pub(super) fn document(text: Input<'_>, limits: Limits) -> Option<Document> {
    match (limits.max_depth, limits.max_values) {
        (None, None) => at_best_level(ReadDocument {
            text,
            limits,
            bounds: Unbounded,
        }),
        (levels, None) => at_best_level(ReadDocument {
            text,
            limits,
            bounds: Within::new(levels, Uncounted),
        }),
        (levels, Some(values)) => at_best_level(ReadDocument {
            text,
            limits,
            bounds: Within::new(levels, ValuesLeft(values)),
        }),
    }
}

/// Reads a text into a value. It has no more bytes than the limits allow.
pub(super) fn value(bytes: &[u8], limits: Limits) -> Option<Value> {
    match (limits.max_depth, limits.max_values) {
        (None, None) => at_best_level(ReadValue { bytes, bounds: Unbounded }),
        (levels, None) => at_best_level(ReadValue {
            bytes,
            bounds: Within::new(levels, Uncounted),
        }),
        (levels, Some(values)) => at_best_level(ReadValue {
            bytes,
            bounds: Within::new(levels, ValuesLeft(values)),
        }),
    }
}

/// Reads a text into a document, at one level.
pub(super) struct ReadDocument<'b, W> {
    /// The text.
    pub(super) text: Input<'b>,
    /// What it's refused for besides a fault.
    pub(super) limits: Limits,
    /// The part of the limits that the parser core looks after.
    pub(super) bounds: W,
}

/// Where the text of a document comes from.
pub(super) enum Input<'b> {
    /// Bytes that get copied, in UTF-8 or not.
    Bytes(&'b [u8]),
    /// A text in a buffer that the document keeps. It's only taken if the text has no fault.
    Owned(&'b mut Option<Padded>),
}

impl<W: Bounds> Task for ReadDocument<'_, W> {
    type Answer = Option<Document>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Option<Document> {
        let ReadDocument { text, limits, bounds } = self;
        let mut copy = None;
        let buffer = match text {
            Input::Bytes(bytes) => {
                if bytes.len() <= limits.longest as usize {
                    copy = Padded::copy_checked(bytes, Utf8::Unknown, level).ok().flatten();
                }
                &mut copy
            }
            Input::Owned(buffer) => buffer,
        };
        let (table, large) = table(buffer.as_ref()?, limits, bounds, level)?;
        Some(Document::new(buffer.take()?.into_text(), table, large))
    }
}

/// Returns the nodes of `text` and its large objects.
#[inline(always)]
fn table<W: Bounds, L: Level>(text: &Padded, limits: Limits, bounds: W, level: L) -> Option<(Table, Vec<LargeObject>)> {
    let build = TableBuilder::new(limits.expected_length(text.len()));
    let (table, large) = bounds.parsed(&text.lend(), build, level)?.finish();
    if limits.need_nodes() && duplicates::first(text.text(), &table).ok()?.is_some() {
        return None;
    }
    let large = if large.is_empty() { Vec::new() } else { LargeObject::all(&large).ok()? };
    Some((table, large))
}

/// Reads a text into a value, at one level.
pub(super) struct ReadValue<'b, W> {
    /// The text, in UTF-8 or not. It has no more bytes than the limits allow.
    pub(super) bytes: &'b [u8],
    /// The limits that the parser core looks after.
    pub(super) bounds: W,
}

impl<W: Bounds> Task for ReadValue<'_, W> {
    type Answer = Option<Value>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Option<Value> {
        let ReadValue { bytes, bounds } = self;
        let (mut room, long);
        let text = if bytes.len() <= StackRoom::LONGEST {
            room = StackRoom::new();
            room.copy_checked(bytes, Utf8::Unknown, level)?
        } else {
            long = Padded::copy_checked(bytes, Utf8::Unknown, level).ok()??;
            long.lend()
        };
        let mut stack = Room::new();
        bounds.parsed(&text, ValueOfText::new(bytes, &mut stack), level)?.finish().ok()
    }
}

/// Checks a text and keeps nothing of it. The answer is whether it's in UTF-8 and has no fault.
pub(super) enum CheckText<'b> {
    /// Bytes that get copied for the check, and whether they are in UTF-8 for sure. There are no more of them than a text
    /// can have.
    Bytes(&'b [u8], Utf8),
    /// A text that has zero bytes after it already.
    Padded(&'b Padded),
}

impl Task for CheckText<'_> {
    type Answer = bool;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> bool {
        let (mut room, long);
        let text = match self {
            CheckText::Bytes(bytes, utf8) if bytes.len() <= StackRoom::LONGEST => {
                room = StackRoom::new();
                room.copy_checked(bytes, utf8, level)
            }
            CheckText::Bytes(bytes, utf8) => {
                long = Padded::copy_checked(bytes, utf8, level);
                long.as_ref().ok().and_then(|text| text.as_ref()).map(Padded::lend)
            }
            CheckText::Padded(text) => Some(text.lend()),
        };
        text.is_some_and(|text| parser::read(&text, &mut Check::default(), level).is_ok())
    }
}

/// What the parser core looks after besides the grammar. Each kind gets a copy of the core.
pub(super) trait Bounds {
    /// Passes what `text` says to `build`, and returns it if the whole text has been read.
    fn parsed<B: Build, L: Level>(self, text: &PaddedText<'_>, build: B, level: L) -> Option<B>;
}

/// Nothing.
pub(super) struct Unbounded;

impl Bounds for Unbounded {
    #[inline(always)]
    fn parsed<B: Build, L: Level>(self, text: &PaddedText<'_>, build: B, level: L) -> Option<B> {
        // A panic inside the core would drop the build where it lies, and the destructor would get a reference to it. The
        // compiler then keeps every field of the build in memory for the whole loop. So nothing drops it there, and a
        // panic inside the core leaks what has been built.
        let mut build = ManuallyDrop::new(build);
        let end = parser::read(text, &mut *build, level);
        kept(ManuallyDrop::into_inner(build), end)
    }
}

/// The number of levels, and the number of values if `C` counts them.
pub(super) struct Within<C> {
    /// The most levels.
    levels: usize,
    /// Counts the values.
    values: C,
}

impl<C> Within<C> {
    /// Creates the bounds for at most `levels` levels, or for any number of them.
    pub(super) fn new(levels: Option<usize>, values: C) -> Within<C> {
        // No text has that many levels.
        let levels = levels.unwrap_or(usize::MAX);
        Within { levels, values }
    }
}

impl<C: CountValues> Bounds for Within<C> {
    #[inline(always)]
    fn parsed<B: Build, L: Level>(self, text: &PaddedText<'_>, build: B, level: L) -> Option<B> {
        // A panic must not reach the destructor of the build here either, as for [`Unbounded`].
        let mut limited = ManuallyDrop::new(Limited::new(build, self.levels, self.values));
        let end = parser::read(text, &mut *limited, level);
        kept(ManuallyDrop::into_inner(limited).into_parts().0, end)
    }
}

/// Returns `build` if the text that it was built from has no fault.
#[inline(always)]
fn kept<B>(build: B, end: Result<(), Fault>) -> Option<B> {
    if end.is_ok() {
        Some(build)
    } else {
        discard(build);
        None
    }
}

/// Drops what has been built from a text with a fault.
///
/// The parser core keeps `build` in registers only if no other function gets a reference to it. The destructor would get
/// one, and here it gets one to a copy.
#[cold]
#[inline(never)]
fn discard<B>(build: B) {
    drop(build);
}
