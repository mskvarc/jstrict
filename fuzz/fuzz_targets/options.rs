//! jstrict finds the first fault that the grammar of RFC 8259 or an option has with a text.
#![no_main]

use jstrict_oracles::{
    reference::{self, Limits},
    subject::SUBJECT,
};
use libfuzzer_sys::{
    arbitrary::{self, Arbitrary},
    fuzz_target,
};

/// A text, and what it may have.
#[derive(Arbitrary, Debug)]
struct Input<'a> {
    /// The levels that it may have.
    levels: Option<u8>,
    /// The values that it may have.
    values: Option<u8>,
    /// Whether its keys have to differ.
    unique_keys: bool,
    /// The text.
    text: &'a [u8],
}

fuzz_target!(|input: Input<'_>| {
    let limits = Limits {
        levels: input.levels.map(usize::from),
        values: input.values.map(usize::from),
        unique_keys: input.unique_keys,
    };
    assert_eq!((SUBJECT.read_within)(input.text, limits), reference::read_within(input.text, limits));
});
