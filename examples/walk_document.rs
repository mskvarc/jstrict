//! How do I find every link in JSON of any shape?
//!
//! You need this when you don't know where in the JSON something is, such as a link, a secret or an old name. `walk`
//! visits every value, and its `path` says where the value is that you just got.
//!
//! A `for` loop consumes the walk, and then you can't ask it for the path. Use `while let`. The walk doesn't
//! recurse, so deep nesting can't overflow the stack, as it could in a function that calls itself.

use jstrict::{Document, ParseError, ValueRef, json};

/// Returns the path and the text of every string that starts with `https://`, in the order of the JSON.
fn links<'a>(root: impl Into<ValueRef<'a>>) -> Vec<(String, &'a str)> {
    let mut found = Vec::new();
    let mut walk = root.into().walk();
    while let Some(value) = walk.next() {
        if let Some(link) = value.as_str().filter(|text| text.starts_with("https://")) {
            found.push((walk.path(), link));
        }
    }
    found
}

fn main() -> Result<(), ParseError> {
    let document = Document::parse(r#"{"home": "https://example.org", "more": [7, {"a/b": "https://example.com"}]}"#)?;
    let expected = [("/home", "https://example.org"), ("/more/1/a~1b", "https://example.com")];
    assert_eq!(links(&document), expected.map(|(path, link)| (path.to_owned(), link)));

    // A path is a JSON Pointer, so it leads back to the value. The key `a/b` has an escape in it.
    assert!(document.pointer("/more/1/a~1b").is_ok_and(|link| link == "https://example.com"));

    // The same function takes a `Value`.
    assert_eq!(links(&json!({"href": "https://example.net"})).len(), 1);

    let deep = "[".repeat(100_000) + "\"https://example.org\"" + &"]".repeat(100_000);
    assert_eq!(links(&Document::parse(&deep)?).len(), 1);
    Ok(())
}
