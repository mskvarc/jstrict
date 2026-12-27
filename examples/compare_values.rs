//! Compares two texts in three ways: by meaning, down to order and spelling, and byte by byte.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Document, ParseError, json};

fn main() -> Result<(), ParseError> {
    let ours = Document::parse(r#"{"id": 7, "size": 1.0}"#)?;
    for text in [
        r#"{"id": 7, "size": 1.0}"#,
        r#"{ "id": 7, "size": 1.0 }"#,
        r#"{"size": 1, "id": 7}"#,
        r#"{"size": "1", "id": 7}"#,
    ] {
        let theirs = Document::parse(text)?;
        println!("{text}");
        println!("  the same JSON, whatever the order of members and the spelling of numbers: {}", ours == theirs);
        println!("  the same order and the same digits too: {}", ours.is_identical(&theirs));
        println!("  the same bytes: {}", ours.source() == theirs.source());
    }

    // You can also compare a document with a value, which keeps tests short.
    assert_eq!(ours, json!({"size": 1, "id": 7}));
    Ok(())
}
