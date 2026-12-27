//! Finds every duplicate key in a text and its location, and shows how to read duplicates and how to refuse them.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Document, Error, ObjectRef, ParseOptions, ValueRef};

/// A text with two objects that repeat a key.
const TEXT: &str = r#"{
  "id": 1,
  "tags": {"color": "red", "color": "blue"},
  "id": 2
}"#;

/// Prints every member whose key already occurred in the same object, on every level.
fn report<'a>(root: impl Into<ValueRef<'a>>) {
    let objects = root.into().walk().filter_map(ValueRef::as_object);
    for member in objects.flat_map(ObjectRef::duplicates) {
        match member.key_location() {
            Some(at) => println!("{:?} again at {at}", member.key()),
            None => println!("{:?} again", member.key()),
        }
    }
}

fn main() -> Result<(), Error> {
    // By default, duplicates are kept.
    let doc = Document::parse(TEXT)?;
    report(&doc);

    // The name of each lookup says what it does with them.
    let object = doc.root();
    if let Err(error) = object.get_required("id") {
        println!("get_required: {error}");
    }
    if let Some(object) = object.as_object() {
        println!("get_last: {:?}", object.get_last("id"));
        println!("get_all: {:?}", object.get_all("id").collect::<Vec<_>>());
    }

    // If you don't want any, refuse the text.
    if let Err(error) = ParseOptions::new().reject_duplicate_keys().parse_document(TEXT) {
        println!("refused: {error}");
    }
    Ok(())
}
