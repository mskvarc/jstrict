//! Many threads that read one document and one value at the same time, through everything that reads them.
//!
//! A document finds the lines of its text when somebody asks for a place, and keeps them for the next one, so threads can
//! meet there. Under `ThreadSanitizer` this also shows that they do so without a data race.

use std::{
    hash::{BuildHasher, RandomState},
    sync::Barrier,
    thread,
};

use jstrict::{Document, Value, ValueRef, canonical};

/// How many threads read.
const THREADS: usize = 16;

/// A text of many lines, in which an object has enough members for an index.
fn text() -> String {
    let members: Vec<_> = (0..300)
        .map(|number| format!("\"key {number}\":\n  [{number}, \"\u{e9}\\n\", {{\"a/b\": {number}.50}}]"))
        .collect();
    format!("{{{}}}", members.join(",\n"))
}

/// What a thread finds that reads a value, beginning with the member of this number.
fn read(root: ValueRef<'_>, hasher: &RandomState, first: usize) -> (String, String, String, u64, Vec<String>) {
    let object = root.as_object().unwrap();
    let mut found: Vec<_> = (first..first + 300)
        .map(|number| {
            let member = object.get_required(&format!("key {}", number % 300)).unwrap();
            let place = member.location().map(|at| (at.line(), at.column()));
            format!("{} {member} {place:?}", number % 300)
        })
        .collect();
    found.sort_unstable();
    let mut walk = root.walk();
    walk.nth(500 + first);
    assert_eq!(root.get_required("key 7").unwrap(), root.get_required("key 7").unwrap());
    (
        root.to_string(),
        format!("{root:#}"),
        canonical::to_string(root).unwrap(),
        hasher.hash_one(root),
        found,
    )
}

#[test]
fn threads_that_read_the_same_value_find_the_same() {
    let text = text();
    let (document, hasher) = (Document::parse(&text).unwrap(), RandomState::new());
    let value = Value::parse(&text).unwrap();
    let start = Barrier::new(THREADS);
    let found: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|number| {
                let (document, value, hasher, start) = (&document, &value, &hasher, &start);
                scope.spawn(move || {
                    start.wait();
                    assert_eq!(document.root(), ValueRef::from(value));
                    (read(document.root(), hasher, number * 17), read(value.into(), hasher, number * 17))
                })
            })
            .collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    // Nobody has asked this document for anything before.
    let alone = Document::parse(&text).unwrap();
    let expected = (read(alone.root(), &hasher, 0), read((&value).into(), &hasher, 0));
    for found in found {
        assert_eq!(found, expected);
    }
}
