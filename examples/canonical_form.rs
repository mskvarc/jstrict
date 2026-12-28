//! How do I hash JSON so that the spelling doesn't matter?
//!
//! You need this to sign a document, or to find out whether you have seen it before. The canonical form of RFC 8785 is
//! the same text for every spelling of the same JSON.
//!
//! The canonical form writes every number as a double, so a number with more digits is rounded. Two orders with
//! different totals can then have the same hash. Check for such numbers before you sign.

use jstrict::{Document, Error, Number, ValueRef, canonical};
use sha2::{Digest, Sha256};

/// Returns the first number that the canonical form would round.
fn rounded(document: &Document) -> Option<&Number> {
    document.walk().filter_map(ValueRef::as_number).find(|number| number.to_f64().is_none())
}

/// Returns the hash, or `None` if a number would be rounded.
fn hash(text: &str) -> Result<Option<[u8; 32]>, Error> {
    let document = Document::parse(text)?;
    if rounded(&document).is_some() {
        return Ok(None);
    }
    Ok(Some(Sha256::digest(canonical::to_string(&document)?).into()))
}

fn main() -> Result<(), Error> {
    let first = hash(r#"{"total": 1.50, "id": 7}"#)?;
    assert!(first.is_some());
    assert_eq!(first, hash(r#"{ "id": 7.0, "total": 1.5 }"#)?);
    assert_ne!(first, hash(r#"{"id": 7, "total": 1.51}"#)?);

    // Without the check, these two would have the same hash.
    let (one, other) = (r#"{"total": 1.00000000000000000001}"#, r#"{"total": 1.00000000000000000002}"#);
    assert_eq!(canonical::to_string(&Document::parse(one)?)?, canonical::to_string(&Document::parse(other)?)?);
    assert_eq!((hash(one)?, hash(other)?), (None, None));

    // A duplicate key has no canonical form.
    assert!(hash(r#"{"id": 7, "id": 8}"#).is_err());
    Ok(())
}
