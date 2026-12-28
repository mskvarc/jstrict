//! How do I find duplicate keys at every depth?
//!
//! You need this when you want to report all of them at once, for example in a tool that checks files. If you only want
//! to refuse such a text, `ParseOptions::reject_duplicate_keys` does that and stops at the first one.
//!
//! `duplicates` looks at one object and not at the objects inside it, so `walk` has to visit all of them.

use jstrict::{Document, ObjectRef, ParseError, ParseOptions, ValueRef};

/// Returns each key that the same object had before, with its line and its column.
fn duplicates(document: &Document) -> Vec<(&str, usize, usize)> {
    let objects = document.walk().filter_map(ValueRef::as_object);
    let members = objects.flat_map(ObjectRef::duplicates);
    members
        .filter_map(|member| member.key_location().map(|at| (member.key(), at.line(), at.column())))
        .collect()
}

fn main() -> Result<(), ParseError> {
    let text = r#"{
  "id": 1,
  "tags": {"color": "red", "color": "blue"},
  "id": 2
}"#;
    let document = Document::parse(text)?;
    assert_eq!(duplicates(&document), [("id", 4, 3), ("color", 3, 28)]);

    // The root alone has only one of them.
    assert_eq!(document.root().as_object().map(|object| object.duplicates().count()), Some(1));

    let error = ParseOptions::new().reject_duplicate_keys().parse_document(text).err();
    let expected = r#"duplicate key "color" at line 3, column 28, first at line 3, column 12"#;
    assert_eq!(error.map(|error| error.to_string()).as_deref(), Some(expected));
    Ok(())
}
