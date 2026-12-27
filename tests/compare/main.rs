//! `==`, `Hash` and `is_identical` of values and documents.
//!
//! `PROPTEST_CASES` sets the number of random pairs, which is 2,000 without it.

mod hashes;
mod hostile;
mod impls;
mod random;
mod small_values;

use std::hash::{BuildHasher, Hash, RandomState};

use jstrict::Value;

/// The value of a text.
fn value(text: &str) -> Value {
    Value::parse(text).unwrap()
}

/// Whether two values have the same hash.
fn have_one_hash(left: &impl Hash, right: &impl Hash) -> bool {
    let hasher = RandomState::new();
    hasher.hash_one(left) == hasher.hash_one(right)
}
