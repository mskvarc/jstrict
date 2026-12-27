//! The canonical form is the one that the oracles make from the words of RFC 8785, and there is none in the same cases.
#![no_main]

use jstrict_oracles::{canonical::canonical, reference::read, subject::SUBJECT};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &[u8]| {
    let expected = read(text).ok().and_then(|reading| canonical(&reading.events));
    assert_eq!((SUBJECT.canonical)(text), expected);
});
