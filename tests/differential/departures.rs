//! Where a parser departs from the grammar, and why.
//!
//! Each entry of a list of departures is shown here on its example, so that none outlives the fault or the limit it
//! describes.

use jstrict_oracles::{
    difference::Difference,
    event::depth,
    parsers::{Keeps, jstrict_0_16},
    reference::{self, Fault, FaultKind},
    subject::{SUBJECT, every_parser},
};

#[test]
fn every_departure_shows_on_its_example() {
    for parser in every_parser() {
        for departure in parser.departures {
            let example = (departure.example)();
            let expected = reference::read(example.as_bytes());
            let differences = parser.differences(example.as_bytes(), &expected);
            assert!(!differences.is_empty(), "{} no longer {}", parser.name, departure.reason);
            assert!(
                differences
                    .iter()
                    .all(|difference| departure.explains.covers(example.as_bytes(), &expected, difference)),
                "{} {}, and more: {differences:?}",
                parser.name,
                departure.reason
            );
        }
    }
}

/// The text is longer than any stack would allow a parser that recurses.
#[test]
fn a_parser_that_keeps_everything_has_no_limit_of_depth() {
    const LEVELS: usize = 100_000;
    let arrays = "[".repeat(LEVELS) + &"]".repeat(LEVELS);
    let objects = r#"{"a":"#.repeat(LEVELS) + "1" + &"}".repeat(LEVELS);
    for text in [arrays, objects] {
        let expected = reference::read(text.as_bytes());
        assert_eq!(depth(&expected.as_ref().unwrap().events), LEVELS);
        for parser in every_parser().filter(|parser| parser.keeps == Keeps::Everything) {
            assert_eq!(parser.unexplained(text.as_bytes(), &expected), [], "{}", parser.name);
        }
        assert!((SUBJECT.canonical)(text.as_bytes()).is_some_and(|canonical| canonical == text));
    }
}

/// RFC 8259 section 7 writes a character past U+FFFF as two escapes that follow each other.
#[test]
fn jstrict_0_16_joins_surrogates_that_are_not_adjacent() {
    for escape in [r#"\""#, r"\\", r"\/", r"\b", r"\f", r"\n", r"\r", r"\t", r"\n\t"] {
        let text = format!(r#""\uD800{escape}\uDC00""#);
        let expected = reference::read(text.as_bytes());
        assert_eq!(
            expected,
            Err(Fault {
                kind: FaultKind::LoneSurrogate,
                offset: 1
            }),
            "{text}"
        );
        for parser in every_parser() {
            let joins = parser.name == jstrict_0_16::PARSER.name;
            let differences = parser.differences(text.as_bytes(), &expected);
            assert_eq!(matches!(differences.as_slice(), [Difference::Accepts(_)]), joins, "{} on {text}", parser.name);
        }
    }
}

#[test]
fn no_parser_joins_surrogates_with_anything_else_between_them() {
    for text in [
        r#""\uD800x\uDC00""#,
        r#""\uD800\uD800\uDC00""#,
        r#""\uD800 \uDC00""#,
        r#""\uD800""#,
        r#""\uDC00""#,
        r#""\uDC00\uD800""#,
    ] {
        for parser in every_parser() {
            assert_eq!((parser.read)(text.as_bytes()), None, "{} accepts {text}", parser.name);
        }
    }
}
