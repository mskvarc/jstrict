//! The vectors of json-canon, an implementation of RFC 8785 in Go: doubles whose texts V8 has written, and texts with their
//! canonical form.

use std::fs;

use jstrict_oracles::{float_text, reference::Limits, subject::SUBJECT};
use serde_json::Value;

use crate::files::fetched;

/// The files of doubles and the number of lines in each.
const DOUBLES: [(&str, usize); 2] = [("golden_vectors.csv", 54_445), ("golden_stress_vectors.csv", 231_917)];

/// The records of `reject.jsonl` that have a canonical form here, with that form and the reason. The last one of the file is
/// about the arguments of the program.
const NOT_REFUSED: [(&str, &str, &str); 7] = [
    ("VEC-REJ-0001", "0", NEGATIVE_ZERO),
    ("VEC-REJ-0002", "0", NEGATIVE_ZERO),
    ("VEC-REJ-0003", "0", NEGATIVE_ZERO),
    ("VEC-REJ-0016", "\"\u{fdd0}\"", NONCHARACTER),
    ("VEC-REJ-0017", "\"\u{fffe}\"", NONCHARACTER),
    ("VEC-REJ-0018", "\"\u{ffff}\"", NONCHARACTER),
    (
        "VEC-REJ-0021",
        "0",
        "the double nearest to a very small number is zero, and RFC 8785 refuses no such number",
    ),
];

/// RFC 8785 section 3.2.2.3 takes the text of a number from ECMA-262.
const NEGATIVE_ZERO: &str = "`Number::toString` of ECMA-262 writes 0 for negative zero";

/// RFC 8785 builds on I-JSON.
const NONCHARACTER: &str = "RFC 7493 section 2.1 has no noncharacters, but RFC 8259 has, and jstrict takes every text of RFC 8259";

/// The records of `offsets.jsonl` whose fault is elsewhere here, with its place and the reason.
const OTHER_PLACES: [(&str, Option<usize>, &str); 2] = [
    (
        "VEC-OFF-0002",
        Some(1),
        "half of a surrogate pair is the fault, and not the escape that stands behind it",
    ),
    ("VEC-OFF-0003", None, NONCHARACTER),
];

/// The records of a file of vectors that have a text, or `None` without the corpus.
fn records(file: &str) -> Option<Vec<Value>> {
    let lines = fs::read_to_string(fetched("json-canon/conformance/vectors")?.join(file)).unwrap();
    let records = lines.lines().map(|line| serde_json::from_str(line).unwrap());
    Some(records.filter(|record: &Value| record.get("mode").is_some()).collect())
}

/// A field that holds a text.
fn text<'a>(record: &'a Value, field: &str) -> &'a str {
    record[field].as_str().unwrap()
}

#[test]
fn a_double_has_the_text_of_v8_and_comes_back_from_it() {
    let Some(directory) = fetched("json-canon/jcsfloat/testdata") else { return };
    for (file, count) in DOUBLES {
        let lines = fs::read_to_string(directory.join(file)).unwrap();
        for line in lines.lines() {
            let (bits, text) = line.split_once(',').unwrap();
            let double = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
            assert_eq!(
                (float_text::double(double).as_deref(), (SUBJECT.write_double)(double).as_deref()),
                (Some(text), Some(text)),
                "{line}"
            );
            assert_eq!((SUBJECT.canonical)(text.as_bytes()).as_deref(), Some(text), "{line}");
            // Adding zero takes the sign off a negative zero, whose text has none.
            assert_eq!((SUBJECT.read_double)(text).map(f64::to_bits), Some((double + 0.0).to_bits()), "{line}");
        }
        assert_eq!(lines.lines().count(), count, "{file}");
    }
}

#[test]
fn a_text_has_the_canonical_form_of_the_vectors() {
    let Some(records) = records("core.jsonl") else { return };
    for record in &records {
        let form = (SUBJECT.canonical)(text(record, "input").as_bytes());
        assert_eq!(form.as_deref(), Some(text(record, "want_stdout")), "{record}");
    }
    assert_eq!(records.len(), 35);
}

#[test]
fn a_text_has_no_canonical_form_where_the_vectors_have_none() {
    let Some(records) = records("reject.jsonl") else { return };
    let mut not_refused = Vec::new();
    for record in &records {
        if let Some(form) = (SUBJECT.canonical)(text(record, "input").as_bytes()) {
            not_refused.push((text(record, "id"), form));
        }
    }
    assert_eq!(records.len(), 21);
    assert_eq!(not_refused, NOT_REFUSED.map(|(id, form, _)| (id, form.to_owned())));
}

#[test]
fn a_text_is_canonical_as_the_vectors_say() {
    let Some(records) = records("verify.jsonl") else { return };
    for record in &records {
        let input = text(record, "input");
        let is_canonical = (SUBJECT.canonical)(input.as_bytes()).as_deref() == Some(input);
        assert_eq!(is_canonical, record["want_exit"] == 0, "{record}");
    }
    assert_eq!(records.len(), 13);
}

#[test]
fn a_fault_is_where_the_vectors_have_it() {
    let Some(records) = records("offsets.jsonl") else { return };
    let limits = Limits {
        unique_keys: true,
        ..Limits::default()
    };
    for record in &records {
        let id = text(record, "id");
        let fault = (SUBJECT.read_within)(text(record, "input").as_bytes(), limits).err();
        let listed = text(record, "want_stderr_contains").strip_prefix("at byte ").unwrap().parse().ok();
        let expected = OTHER_PLACES.iter().find(|(other, ..)| *other == id).map_or(listed, |(_, place, _)| *place);
        assert_eq!(fault.map(|fault| fault.offset), expected, "{record}");
    }
    assert_eq!(records.len(), 4);
}
