//! Hashes the canonical form of RFC 8785, so that two spellings of the same JSON get the same hash.
//!
//! The canonical form writes every number as a double, so check whether it would round a number before you sign.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Document, Error, Number, ValueRef, canonical};
use sha2::{Digest, Sha256};

/// The first number that the canonical form would round.
fn rounded<'a>(root: impl Into<ValueRef<'a>>) -> Option<&'a Number> {
    let mut numbers = root.into().walk().filter_map(ValueRef::as_number);
    numbers.find(|number| number.to_f64().is_none())
}

fn main() -> Result<(), Error> {
    for text in [
        r#"{"total": 1.50, "id": 7}"#,
        r#"{ "id": 7.0, "total": 1.5 }"#,
        r#"{"id": 7, "total": 1.50000000000000000001}"#,
        r#"{"id": 7, "id": 8}"#,
    ] {
        let doc = Document::parse(text)?;
        if let Some(number) = rounded(&doc) {
            println!("{text}: not signed, because {number} would be rounded");
            continue;
        }
        match canonical::to_string(&doc) {
            Ok(form) => {
                println!("{text}: {form}");
                print!("    SHA-256 ");
                for byte in Sha256::digest(form) {
                    print!("{byte:02x}");
                }
                println!();
            }
            Err(error) => println!("{text}: not signed, because of {error}"),
        }
    }
    Ok(())
}
