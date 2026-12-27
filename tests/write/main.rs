//! What the writer gives, for both representations and through each of its outputs.
//!
//! The corpus and the fuzz target `roundtrip` compare whole texts with the reference, and `golden` does so with texts that
//! are written by hand. The other tests are about what a corpus does not show: the ends of the pieces that a text goes out
//! in, outputs that fail or write JSON themselves, and texts of a document that are copied from its source.
//!
//! `PROPTEST_CASES` sets the number of random values, which is 500 without it.

mod copies;
mod golden;
// `write_to` writes to an `io::Write`, which needs `std`.
#[cfg(feature = "std")]
mod outputs;
mod pieces;
mod strings;
mod values;

use std::env;

use proptest::prelude::ProptestConfig;

/// How many random values each test has.
fn random_values() -> ProptestConfig {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok());
    ProptestConfig::with_cases(cases.unwrap_or(500))
}
