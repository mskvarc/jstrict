//! jstrict reads what the grammar of RFC 8259 allows, refuses the rest, and never panics. A document and its value then give
//! the same answers to every method that reads them.
#![no_main]

use jstrict_oracles::{reference, representations, subject::SUBJECT};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &[u8]| {
    assert_eq!(SUBJECT.parser.unexplained(text, &reference::read(text)), []);
    representations::assert_alike(text);
});
