//! Numbers from texts and from the types of Rust, back into those, and against each other.
//!
//! `PROPTEST_CASES` sets the number of random cases of each property, which is 2,000 without it.

mod equality;
mod integers;
mod parts;
mod reading_floats;
mod short_texts;
mod writing_floats;

use std::env;

use jstrict::NumberBuf;
use proptest::prelude::ProptestConfig;

/// How many cases each property runs.
fn cases() -> ProptestConfig {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok());
    ProptestConfig::with_cases(cases.unwrap_or(2_000))
}

/// The number with this text.
fn number(text: &str) -> NumberBuf {
    text.parse().unwrap()
}

/// Another text of the integer with these digits, which has its point `places` digits further left and an exponent that
/// makes up for it. Extra zeros go behind the digits, and the exponent makes up for them too.
fn respelled(negative: bool, digits: &str, places: usize, zeros: usize) -> String {
    let digits = format!("{digits:0<length$}", length = digits.len() + zeros);
    let padded = format!("{digits:0>length$}", length = places + 1);
    let (whole, fraction) = padded.split_at(padded.len() - places);
    let sign = if negative { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    let exponent = i128::try_from(places).unwrap() - i128::try_from(zeros).unwrap();
    // A digit of `whole` that is a zero in front has to go, unless it is the only one.
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    format!("{sign}{whole}{point}{fraction}e{exponent}")
}
