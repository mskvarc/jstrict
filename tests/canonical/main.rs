//! The canonical form of RFC 8785.
//!
//! `PROPTEST_CASES` sets the number of random values, which is 2,000 without it.

mod errors;
mod examples;
mod hostile;
mod random;

use jstrict::{CanonicalErrorKind, Document, Value, canonical};

/// The canonical form of a text, which is the same for its value and its document.
fn canonical_text(text: &str) -> Result<String, CanonicalErrorKind> {
    let value = canonical::to_string(&Value::parse(text).unwrap()).map_err(|error| error.kind());
    let document = canonical::to_string(&Document::parse(text).unwrap()).map_err(|error| error.kind());
    assert_eq!(value, document, "{text}");
    value
}
