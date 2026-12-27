//! Why a [`Reader`](crate::Reader) stops, and the error for it.

use crate::{
    location::Location,
    parse::{
        ParseError,
        fault::Fault,
        limits::Limits,
        reader::{state::Open, text::ReaderText},
    },
    scan::end_of_string,
    span::Span,
};
use alloc::boxed::Box;

/// Why a reader stops.
pub(super) enum Stop {
    /// The text isn't JSON, or it's past a limit.
    Fault(Fault),
    /// An object has a key twice.
    Duplicate {
        /// The key.
        key: Box<str>,
        /// The offset of the first one.
        first: usize,
        /// The offset of the second one.
        second: usize,
    },
}

impl Stop {
    /// Returns the error, for a reader of `text` with `limits` that is inside of `innermost`.
    pub(super) fn into_error(self, text: &ReaderText<'_>, limits: Limits, innermost: Option<&Open>) -> ParseError {
        let (bytes, end, text) = (text.bytes(), text.end(), text.text());
        match self {
            Stop::Duplicate { key, first, second } => {
                let location = |start: usize| {
                    let from_here = text.get(start..).unwrap_or_default();
                    Location::new(text, Span::new(start, start + end_of_string(from_here.as_bytes())))
                };
                ParseError::duplicate_key(key, location(first), location(second))
            }
            Stop::Fault(fault) => {
                // If the text only ends too early, what's behind it is the fault, unless there's nothing.
                let fault = end.filter(|_| fault.is_end()).unwrap_or(fault);
                let error = ParseError::of_fault(fault, bytes, limits);
                match innermost {
                    Some(open) if fault.is_end() => {
                        let bracket = Location::new(text, Span::new(open.start, open.start + 1));
                        error.inside((open.container, bracket))
                    }
                    Some(_) | None => error,
                }
            }
        }
    }
}
