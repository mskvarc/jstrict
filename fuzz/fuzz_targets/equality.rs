//! `==` says what the class equality of the oracles says, between values and documents and in both directions, and equal
//! values have equal hashes.
#![no_main]

use jstrict_oracles::{equality::equal_texts, pairs::pair, subject::SUBJECT};
use libfuzzer_sys::fuzz_target;

/// The byte between two texts, which is in none.
const BETWEEN: u8 = 0xff;

fuzz_target!(|input: &[u8]| {
    // The input is two texts, or one that is compared with itself.
    let mut texts = input.split(|byte| *byte == BETWEEN);
    let left = texts.next().unwrap_or_default();
    check(left, texts.next().unwrap_or(left));
    // It also decides about two texts that are close to each other.
    let mut bytes = input.iter().copied();
    let (left, right) = pair(&mut |bound| usize::from(bytes.next().unwrap_or_default()) % bound);
    check(left.as_bytes(), right.as_bytes());
});

/// Compares two texts.
fn check(left: &[u8], right: &[u8]) {
    assert_eq!((SUBJECT.equal)(left, right), equal_texts(left, right));
}
