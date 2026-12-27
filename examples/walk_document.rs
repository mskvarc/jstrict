//! Walks JSON of any shape and collects the strings that look like a URL, each with its path and location.
//!
//! The same code works for a document and for a value. The walk doesn't recurse, so no depth can overflow the stack.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Document, Location, ParseError, ValueRef, json};

/// A string that was found.
struct Found<'a> {
    /// The keys and indices that lead to it, as a JSON Pointer.
    path: String,
    /// The string.
    url: &'a str,
    /// Its line and column, if it's part of a document.
    at: Option<Location>,
}

/// Every string in `root` that starts with `https://`, in the order of the text.
fn urls<'a>(root: impl Into<ValueRef<'a>>) -> Vec<Found<'a>> {
    let mut found = Vec::new();
    // The iterator knows the path of the value it returned last, so use `while let` to keep it around.
    let mut walk = root.into().walk();
    while let Some(value) = walk.next() {
        if let Some(url) = value.as_str().filter(|text| text.starts_with("https://")) {
            found.push(Found {
                path: walk.path(),
                url,
                at: value.location(),
            });
        }
    }
    found
}

fn main() -> Result<(), ParseError> {
    let doc = Document::parse("{\n  \"home\": \"https://example.org\",\n  \"more\": [\"https://example.com\", 7]\n}")?;
    let value = json!({"link": {"href": "https://example.net"}});
    for Found { path, url, at } in urls(&doc).into_iter().chain(urls(&value)) {
        match at {
            Some(at) => println!("{path}: {url} at {at}"),
            None => println!("{path}: {url}"),
        }
    }
    Ok(())
}
