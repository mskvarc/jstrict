//! Passes over a whole container for a [`Reader`](crate::Reader), with the parser core.
//!
//! The core checks a container in less than half of the time that the reader takes for its tokens. It only says whether
//! the container is JSON and where it ends. If it isn't, the reader goes through it token by token, which finds the
//! same fault and knows what's around it.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    parse::{
        build::{Check, Limited, ValuesLeft},
        padded::PaddedText,
        parser,
        source::{Reading, Source},
        token::Tokens,
    },
    scan::level::{Level, Task},
};

/// A container that starts at `start`.
pub(super) struct Pass<'t> {
    /// The text.
    pub(super) text: &'t PaddedText<'t>,
    /// The offset of the bracket.
    pub(super) start: usize,
    /// How many levels the container may have, itself included.
    pub(super) levels: usize,
    /// How many values may be in it, itself included.
    pub(super) values: usize,
}

/// A container that is JSON and within the limits.
pub(super) struct Passed {
    /// The offset after its closing bracket.
    pub(super) end: usize,
    /// How many more values the text may have.
    pub(super) values: usize,
}

impl Task for Pass<'_> {
    type Answer = Option<Passed>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Option<Passed> {
        let Pass { text, start, levels, values } = self;
        let reading = Reading::new(*text);
        let source = Source::new(&reading);
        let tokens = Tokens::new(source, level);
        let mut check = Check::default();
        let mut build = Limited::new(&mut check, levels, ValuesLeft(values));
        let behind = parser::value(tokens, tokens.token(source.place(start)), &mut build).ok()?;
        // The core has read on to the next token, so there can be whitespace after the bracket.
        let passed = source.between(source.place(start), behind.place());
        let bracket = passed.iter().rposition(|&byte| byte > b' ')?;
        Some(Passed {
            end: start + bracket + 1,
            values: build.into_values().0,
        })
    }
}
