//! Values that somebody chose to be slow or deep.

use std::{
    thread,
    time::{Duration, Instant},
};

use jstrict::{CanonicalError, Document, Location, Value, canonical};

/// So many levels or members that a quadratic step would take minutes.
const MANY: usize = 100_000;

/// The stack of the thread that writes, which has no room for a call for each level.
const STACK: usize = 128 * 1024;

/// The canonical form of the value and of the document of a text.
fn canonical_text(text: &str) -> Result<String, CanonicalError> {
    let start = Instant::now();
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    let both = || (canonical::to_string(&value), canonical::to_string(&document));
    let (value, document) = thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK);
        thread.spawn_scoped(scope, both).unwrap().join().unwrap()
    });
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
    assert_eq!(value.is_ok(), document.is_ok());
    assert!(value.is_err() || value == document);
    document
}

#[test]
fn deep_values_are_written() {
    let arrays = ["[".repeat(MANY), "]".repeat(MANY)].concat();
    assert_eq!(canonical_text(&arrays).unwrap(), arrays);
    let objects = |before: &str, after: &str| [&before.repeat(MANY), "1", &after.repeat(MANY)].concat();
    assert_eq!(canonical_text(&objects(r#"{"b":"#, r#","a":0}"#)).unwrap(), objects(r#"{"a":0,"b":"#, "}"));
    assert!(canonical_text(&["[".repeat(MANY), "1e999".to_owned(), "]".repeat(MANY)].concat()).is_err());
}

#[test]
fn many_members_are_sorted() {
    // Keys that start alike, from the last one to the first one, some with a character that has surrogates.
    let object = |numbers: &mut dyn Iterator<Item = usize>| {
        let members: Vec<_> = numbers
            .map(|number| format!("\"a key that starts like others {number:06}\u{1f600}\":{number}"))
            .collect();
        format!("{{{}}}", members.join(","))
    };
    assert_eq!(canonical_text(&object(&mut (0..MANY).rev())).unwrap(), object(&mut (0..MANY)));
}

#[test]
fn many_equal_keys_are_refused_with_the_first_two_places() {
    let members = vec!["\"a\":0"; MANY].join(",");
    let error = canonical_text(&format!("{{{members}}}")).unwrap_err();
    let column = |place: Option<Location>| place.map(Location::column);
    assert_eq!((column(error.first_key_location()), column(error.location())), (Some(2), Some(8)));
}
