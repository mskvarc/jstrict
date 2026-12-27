//! Every parser against the grammar of RFC 8259, on texts that need no file.
//!
//! The texts are made in order and not at random, so a run covers all of its kind: every short text, every start of a text
//! up to a number of tokens, every byte in every state of a parser, every small change to a text with everything in it, each
//! character and each escape, and every place in a block of bytes. A parser may differ only where its list of departures says
//! why, and `departures` holds those lists to what they say.
//!
//! `grammar` checks the judge itself, with the grammars that the standards print.
//!
//! What jstrict says about a fault is compared as a whole: its kind, its bytes, its line and column, and its path.

mod blocks;
mod bytes_behind_a_start;
mod changed_texts;
mod characters;
mod departures;
mod grammar;
mod short_texts;
mod token_sequences;
mod utf_8;

use jstrict_oracles::{
    reference::{self, Limits},
    subject::{SUBJECT, every_parser},
};

/// Asserts that every parser reads `text` as the reference does, or differs for a known reason.
fn assert_agreement(text: &[u8]) {
    let expected = reference::read(text);
    for parser in every_parser() {
        let differences = parser.unexplained(text, &expected);
        assert_eq!(differences, [], "{} on {:?}", parser.name, text.escape_ascii().to_string());
    }
}

/// Asserts that jstrict finds the first fault of `text` that the grammar or one of these limits has.
fn assert_limits(text: &[u8], limits: Limits) {
    let found = (SUBJECT.read_within)(text, limits);
    assert_eq!(
        found,
        reference::read_within(text, limits),
        "{limits:?} on {:?}",
        text.escape_ascii().to_string()
    );
}
