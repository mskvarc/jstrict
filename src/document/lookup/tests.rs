//! Lookups in objects with and without an index, against a look at every member.

use crate::document::{
    Document,
    Node,
    NodeRef,
    ROOT,
    lookup::{DOCUMENT_INDEXED_FROM, SCANS},
};
use alloc::{format, string::String, vec::Vec};
use core::cell::Cell;

/// The document of an object with these keys, the second of which is written with an escape.
fn object(keys: &[String]) -> Document {
    let members = keys.iter().enumerate().map(|(position, key)| match key.split_at_checked(1) {
        Some(("k", rest)) if position == 1 => format!("\"\\u006b{rest}\":[{position}]"),
        _ => format!("\"{key}\":[{position}]"),
    });
    let text = format!("{{{}}}", members.collect::<Vec<_>>().join(", "));
    Document::parse(text).unwrap()
}

/// Every lookup of `document` gives the positions that `keys` has.
fn check(document: &Document, keys: &[String]) {
    let object = NodeRef::new(document, ROOT);
    let some = keys.iter().step_by(if cfg!(miri) { 37 } else { 1 });
    for key in some.map(String::as_str).chain(["", "k", "absent"]) {
        let positions: Vec<usize> = (0..keys.len()).filter(|&position| keys[position] == key).collect();
        let found = object.find(key);
        assert_eq!(
            found.map(|(first, last)| (first.position, last.position)),
            positions.first().copied().zip(positions.last().copied()),
            "{key}"
        );
        let mut next = found.map(|(first, _)| first);
        for &position in &positions {
            let member = next.unwrap();
            assert_eq!((member.position, NodeRef::new(document, member.key).key_text()), (position, key));
            next = object.following(member);
        }
        assert_eq!(next, None, "{key}");
    }
}

#[test]
fn a_lookup_finds_the_members_in_objects_of_every_size() {
    let threshold = DOCUMENT_INDEXED_FROM as usize;
    for count in [0, 1, 2, threshold - 1, threshold, threshold + 1, 3 * threshold] {
        for different in [1, 2, 7, count.max(1)] {
            let keys: Vec<String> = (0..count).map(|number| format!("k{}", number % different)).collect();
            let document = object(&keys);
            assert_eq!(document.large.len(), usize::from(count >= threshold));
            check(&document, &keys);
        }
    }
}

/// Objects end in another order than they start, and each needs its own index.
#[test]
fn a_large_object_in_a_large_object_has_its_own_index() {
    let members = |object: usize| {
        (0..DOCUMENT_INDEXED_FROM)
            .map(|number| format!("\"key {number}\":{object},"))
            .collect::<Vec<_>>()
            .concat()
    };
    let [first, second, third, last] = [0, 1, 2, 3].map(members);
    let text = format!(r#"[{{{first}"in":{{{second}"in":{{{third}"in":null}}}}}},{{{last}"in":null}}]"#);
    let document = Document::parse(&text).unwrap();
    assert_eq!(document.large.len(), 4);
    assert!(document.large.is_sorted_by_key(|large| large.object));

    let mut items = document.root().as_array().unwrap().iter();
    let first = items.next().unwrap();
    let second = first.get_required("in").unwrap();
    let third = second.get_required("in").unwrap();
    for (object, value) in [first, second, third, items.next().unwrap()].into_iter().enumerate() {
        for number in 0..DOCUMENT_INDEXED_FROM {
            let found = value.get_required(&format!("key {number}")).unwrap();
            assert_eq!(found.source(), Some(&*format!("{object}")));
        }
        assert_eq!(value.get_optional(&format!("key {DOCUMENT_INDEXED_FROM}")), Ok(None));
    }
}

/// Whether the only large object of `document` has an index.
fn has_index(document: &Document) -> bool {
    let [large] = &*document.large else {
        panic!("{} large objects", document.large.len())
    };
    large.keys.get().is_some()
}

#[test]
fn an_index_is_built_by_the_lookup_after_a_few_scans() {
    let keys: Vec<String> = (0..DOCUMENT_INDEXED_FROM).map(|number| format!("k{}", number % 100)).collect();
    let document = object(&keys);
    let object = NodeRef::new(&document, ROOT);
    let first = object.first("k7").unwrap();
    let second = object.following(first).unwrap();
    assert_eq!((first.position, second.position), (7, 107));
    assert!(!has_index(&document));
    assert_eq!(object.find("k7"), Some((first, second)));
    assert!(has_index(&document));
    assert_eq!(
        (object.first("k7"), object.following(first), object.following(second)),
        (Some(first), Some(second), None)
    );

    let copy = document.clone();
    assert!(!has_index(&copy));
    check(&copy, &keys);
    assert!(has_index(&copy));
}

/// A lookup in a large object looks at the key that it finds and at no other one, but for keys with the same hash.
#[test]
fn a_lookup_in_a_large_object_does_not_scan_it() {
    let count = if cfg!(miri) { 300 } else { 10_000 };
    let keys: Vec<String> = (0..count).map(|number| format!("k{number}")).collect();
    let document = object(&keys);
    let object = NodeRef::new(&document, ROOT);
    // The first lookups scan, and the one after them reads every key to build the index.
    for _ in 0..=SCANS {
        assert_eq!(object.find("absent"), None);
    }
    let looked = Cell::new(0);
    let text = |key: Node| {
        looked.set(looked.get() + 1);
        document.table().key(document.source(), key)
    };
    for (position, key) in keys.iter().enumerate() {
        let found = object.find_by(key, text).map(|(first, last)| (first.position, last.position));
        assert_eq!(found, Some((position, position)));
    }
    assert_eq!(object.find_by("absent", text), None);
    assert!(looked.get() <= count + 100, "{} keys read for {count} lookups", looked.get());
}
