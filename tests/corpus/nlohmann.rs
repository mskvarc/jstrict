//! The test data of nlohmann/json, a parser in C++: every character of Unicode, a million numbers of each type with the
//! same numbers in `MessagePack`, and small documents.

use std::{fmt::Debug, fs, iter::once};

use jstrict::{Document, ValueRef};
use jstrict_oracles::{layout::Layout, subject::SUBJECT};
use serde::de::DeserializeOwned;

use crate::{
    files::{fetched, json_below},
    verdicts::Verdicts,
};

/// The characters of Unicode, which are all code points without the halves of surrogate pairs.
const CHARACTERS: usize = 0x11_0000 - 0x800;

/// The numbers in each of the large files.
const NUMBERS: usize = 1_000_000;

/// The files of `json_tests` that RFC 8259 accepts against their names, for the reasons in
/// [`json_checker`](crate::json_checker).
const ACCEPTED_NOW: [&str; 2] = ["fail1.json", "fail18.json"];

/// The document in a file that every parser reads alike, or `None` without the corpus.
fn document(file: &str) -> Option<Document> {
    let text = fs::read(fetched("nlohmann")?.join(file)).unwrap();
    let mut verdicts = Verdicts::default();
    verdicts.add(file, &text);
    verdicts.assert_counts(1, 0);
    Some(Document::parse_owned(text).unwrap())
}

/// The items of the array that a document is.
fn items(document: &Document) -> impl ExactSizeIterator<Item = ValueRef<'_>> {
    document.root().as_array().unwrap().iter()
}

#[test]
fn a_small_document_is_accepted_or_refused_as_its_name_says() {
    let Some(directory) = fetched("nlohmann") else { return };
    for (part, accepted, refused) in [("json.org", 5, 0), ("json_testsuite", 1, 0), ("json_roundtrip", 32, 0), ("json_tests", 5, 31)] {
        let verdicts = Verdicts::of(&json_below(&directory.join(part)).unwrap());
        verdicts.assert_counts(accepted, refused);
        assert!(verdicts.refused.iter().all(|name| name.starts_with("fail")), "{part}");
        let accepted_now: Vec<_> = verdicts.accepted.iter().filter(|name| name.starts_with("fail")).collect();
        assert!(part != "json_tests" || accepted_now == ACCEPTED_NOW, "{accepted_now:?}");
    }
}

#[test]
fn a_compact_text_is_written_as_it_was() {
    let Some(directory) = fetched("nlohmann/json_roundtrip") else { return };
    for file in json_below(&directory).unwrap() {
        let written = (SUBJECT.parser.write)(&file.text, Layout::Compact);
        assert_eq!(written.as_deref().map(str::as_bytes), Some(file.text.trim_ascii()), "{}", file.name);
    }
}

/// RFC 8259 section 8.1 lets a parser treat a byte order mark as an error.
#[test]
fn a_document_with_a_byte_order_mark_is_refused() {
    let Some(file) = fetched("nlohmann/json_nlohmann_tests/bom.json") else {
        return;
    };
    let mut verdicts = Verdicts::default();
    verdicts.add("bom.json", &fs::read(file).unwrap());
    verdicts.assert_counts(0, 1);
}

/// Fails if a file is not the list of all characters, each in a string of its own, with a `null` at the end.
fn assert_has_every_character(file: &str) {
    let Some(document) = document(file) else { return };
    assert_eq!(items(&document).len(), CHARACTERS + 1);
    let mut buffer = [0; 4];
    for (item, character) in items(&document).zip(('\0'..=char::MAX).map(Some).chain(once(None))) {
        match character {
            Some(character) => assert_eq!(item.as_str(), Some(&*character.encode_utf8(&mut buffer))),
            None => assert!(item.is_null()),
        }
    }
}

#[test]
fn every_character_is_read_from_utf_8() {
    assert_has_every_character("json_nlohmann_tests/all_unicode.json");
}

#[test]
fn every_character_is_read_from_escapes() {
    assert_has_every_character("json_nlohmann_tests/all_unicode_ascii.json");
}

/// Fails if the numbers of a file, which `read` turns into a type, are not those of the file in `MessagePack` beside it.
fn assert_same_numbers<T: Debug + DeserializeOwned + PartialEq>(file: &str, read: fn(ValueRef<'_>) -> Option<T>) {
    let Some(document) = document(file) else { return };
    let packed = fs::read(fetched("nlohmann").unwrap().join(file).with_extension("json.msgpack")).unwrap();
    let packed: Vec<T> = rmp_serde::from_slice(&packed).unwrap();
    assert_eq!((items(&document).len(), packed.len()), (NUMBERS, NUMBERS));
    for (item, number) in items(&document).zip(packed) {
        assert_eq!(read(item), Some(number), "{item}");
    }
}

#[test]
fn a_million_floats_are_those_of_message_pack() {
    assert_same_numbers::<f64>("regression/floats.json", |item| item.as_number()?.to_f64_rounded());
}

#[test]
fn a_million_signed_integers_are_those_of_message_pack() {
    assert_same_numbers::<i64>("regression/signed_ints.json", |item| item.as_number()?.to_i64());
}

#[test]
fn a_million_unsigned_integers_are_those_of_message_pack() {
    assert_same_numbers::<u64>("regression/unsigned_ints.json", |item| item.as_number()?.to_u64());
}

#[test]
fn a_million_small_integers_are_read_alike() {
    let Some(document) = document("regression/small_signed_ints.json") else {
        return;
    };
    assert_eq!(
        items(&document)
            .filter(|item| item.as_number().is_some_and(|number| number.to_i64().is_some()))
            .count(),
        NUMBERS
    );
}
