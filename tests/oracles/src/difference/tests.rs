//! Each kind of difference, shown by a parser that is made to have it.

use super::{Departure, Difference, Explained};
use crate::{
    event::{Event, Number, Reading},
    layout::{self, Layout},
    parsers::{Keeps, Parser},
    reference::{self, Fault, FaultKind},
};

/// A text with a key, a number whose text says more than its value, and two containers.
const TEXT: &[u8] = br#"{"a": [1.0]}"#;

/// Reads as the reference does.
fn read(text: &[u8]) -> Option<Reading> {
    reference::read(text).ok()
}

/// Writes as the reference does.
fn write(text: &[u8], layout: Layout) -> Option<String> {
    layout::write(&read(text)?.events, layout)
}

/// A parser without a fault. Each test gives it one.
const FAITHFUL: Parser = Parser {
    name: "faithful",
    read,
    fault: |text| reference::read(text).err(),
    write,
    keeps: Keeps::Everything,
    departures: &[],
};

/// What a parser does otherwise on a text.
fn differences(parser: Parser, text: &[u8]) -> Vec<Difference> {
    parser.differences(text, &reference::read(text))
}

/// What the reference reads from a text, with the number of [`TEXT`] in another form.
fn with_number(text: &[u8], number: &Number) -> Option<Reading> {
    let mut reading = read(text)?;
    for event in &mut reading.events {
        if matches!(event, Event::Number(_)) {
            *event = Event::Number(number.clone());
        }
    }
    Some(reading)
}

#[test]
fn a_faithful_parser_has_no_difference() {
    for text in [TEXT, b"[", b"01", b"null"] {
        assert_eq!(differences(FAITHFUL, text), []);
    }
}

#[test]
fn an_accepted_fault_is_a_difference() {
    let parser = Parser {
        read: |_| read(b"0"),
        ..FAITHFUL
    };
    let fault = Fault {
        kind: FaultKind::Unexpected,
        offset: 1,
    };
    assert_eq!(differences(parser, b"01"), [Difference::Accepts(fault)]);
}

#[test]
fn a_refused_text_is_a_difference() {
    assert_eq!(differences(Parser { read: |_| None, ..FAITHFUL }, TEXT), [Difference::Refuses]);
}

#[test]
fn another_fault_is_a_difference() {
    let expected = Fault {
        kind: FaultKind::Unexpected,
        offset: 1,
    };
    let found = Fault { offset: 2, ..expected };
    let later = |_: &[u8]| {
        Some(Fault {
            kind: FaultKind::Unexpected,
            offset: 2,
        })
    };
    assert_eq!(
        differences(Parser { fault: later, ..FAITHFUL }, b"01"),
        [Difference::Blames { expected, found }]
    );
    assert_eq!(differences(Parser { fault: |_| None, ..FAITHFUL }, b"01"), []);
}

#[test]
fn another_value_is_a_difference() {
    let other_key = |_: &[u8]| {
        Some(Reading {
            events: read(br#"{"b": [1.0]}"#)?.events,
            spans: read(TEXT)?.spans,
        })
    };
    let key = |key: &str| Some(Event::Key(key.to_owned()));
    let expected = [Difference::Reads {
        expected: key("a"),
        found: key("b"),
    }];
    assert_eq!(differences(Parser { read: other_key, ..FAITHFUL }, TEXT), expected);
}

#[test]
fn a_value_that_ends_too_early_or_too_late_is_a_difference() {
    let shorter = |_: &[u8]| {
        let mut reading = read(TEXT)?;
        reading.events.pop();
        Some(reading)
    };
    let expected = [Difference::Reads {
        expected: Some(Event::EndObject),
        found: None,
    }];
    assert_eq!(differences(Parser { read: shorter, ..FAITHFUL }, TEXT), expected);
    let longer = |_: &[u8]| {
        let mut reading = read(TEXT)?;
        reading.events.push(Event::Null);
        Some(reading)
    };
    let expected = [Difference::Reads {
        expected: None,
        found: Some(Event::Null),
    }];
    assert_eq!(differences(Parser { read: longer, ..FAITHFUL }, TEXT), expected);
}

/// `1.0` as a float is the same value, and only a parser that promises the text has to keep it.
#[test]
fn a_number_without_its_text_is_a_difference_for_a_parser_that_keeps_everything() {
    let reading = |text: &[u8]| with_number(text, &Number::Float(1.0));
    let expected = Difference::Reads {
        expected: Some(Event::Number(Number::Text("1.0".to_owned()))),
        found: Some(Event::Number(Number::Float(1.0))),
    };
    assert_eq!(differences(Parser { read: reading, ..FAITHFUL }, TEXT), [expected]);
    assert_eq!(
        differences(
            Parser {
                read: reading,
                keeps: Keeps::Value,
                ..FAITHFUL
            },
            TEXT
        ),
        []
    );
}

#[test]
fn a_wrong_number_is_a_difference_for_every_parser() {
    let reading = |text: &[u8]| with_number(text, &Number::Float(1.5));
    let expected = Difference::Reads {
        expected: Some(Event::Number(Number::Text("1.0".to_owned()))),
        found: Some(Event::Number(Number::Float(1.5))),
    };
    assert_eq!(
        differences(
            Parser {
                read: reading,
                keeps: Keeps::Value,
                ..FAITHFUL
            },
            TEXT
        ),
        [expected]
    );
}

#[test]
fn another_place_is_a_difference() {
    let shifted = |_: &[u8]| {
        let mut reading = read(TEXT)?;
        reading.spans.as_mut()?.pop();
        reading.spans.as_mut()?.first_mut()?.end = 5;
        Some(reading)
    };
    let expected = [
        Difference::Places {
            expected: Some(0..12),
            found: Some(0..5),
        },
        Difference::Places {
            expected: Some(7..10),
            found: None,
        },
    ];
    assert_eq!(differences(Parser { read: shifted, ..FAITHFUL }, TEXT), expected);
}

#[test]
fn missing_places_are_a_difference_for_a_parser_that_keeps_everything() {
    let without = |text: &[u8]| Some(Reading { spans: None, ..read(text)? });
    assert_eq!(differences(Parser { read: without, ..FAITHFUL }, TEXT), [Difference::TellsNoPlaces]);
    assert_eq!(
        differences(
            Parser {
                read: without,
                keeps: Keeps::Value,
                ..FAITHFUL
            },
            TEXT
        ),
        []
    );
}

#[test]
fn another_text_is_a_difference_in_the_layout_that_has_it() {
    let compact = |text: &[u8], _| write(text, Layout::Compact);
    let expected = [Difference::Writes {
        layout: Layout::Indented,
        expected: "{\n  \"a\": [\n    1.0\n  ]\n}".to_owned(),
        found: r#"{"a":[1.0]}"#.to_owned(),
    }];
    assert_eq!(differences(Parser { write: compact, ..FAITHFUL }, TEXT), expected);
    assert_eq!(
        differences(
            Parser {
                write: compact,
                keeps: Keeps::Value,
                ..FAITHFUL
            },
            TEXT
        ),
        expected
    );
}

#[test]
fn a_missing_text_is_a_difference_for_a_parser_that_keeps_everything() {
    let expected = [Difference::WritesNothing(Layout::Compact), Difference::WritesNothing(Layout::Indented)];
    assert_eq!(
        differences(
            Parser {
                write: |_, _| None,
                ..FAITHFUL
            },
            TEXT
        ),
        expected
    );
    let only_compact = |text: &[u8], layout| if layout == Layout::Compact { write(text, layout) } else { None };
    assert_eq!(
        differences(
            Parser {
                write: only_compact,
                ..FAITHFUL
            },
            TEXT
        ),
        [Difference::WritesNothing(Layout::Indented)]
    );
    assert_eq!(
        differences(
            Parser {
                write: |_, _| None,
                keeps: Keeps::Value,
                ..FAITHFUL
            },
            TEXT
        ),
        []
    );
}

/// The indented text of `n` levels takes about `2 * n^2` bytes.
#[test]
fn the_indented_text_of_a_deep_value_is_not_asked_for() {
    let nested = |levels: usize| ("[".repeat(levels) + &"]".repeat(levels)).into_bytes();
    let only_compact = |text: &[u8], layout| if layout == Layout::Compact { write(text, layout) } else { None };
    let parser = Parser {
        write: only_compact,
        ..FAITHFUL
    };
    assert_eq!(differences(parser, &nested(128)), [Difference::WritesNothing(Layout::Indented)]);
    assert_eq!(differences(parser, &nested(129)), []);
}

/// One departure for each kind, and none for an answer that is missing.
#[test]
fn a_departure_explains_its_own_kind_and_nothing_else() {
    let fault = Fault {
        kind: FaultKind::Unexpected,
        offset: 1,
    };
    let accepts = Difference::Accepts(fault);
    let places = Difference::Places {
        expected: Some(0..1),
        found: Some(0..2),
    };
    let writes = Difference::Writes {
        layout: Layout::Indented,
        expected: String::new(),
        found: String::new(),
    };
    let number = |number| Some(Event::Number(number));
    let reads = Difference::Reads {
        expected: number(Number::Text("1e9".to_owned())),
        found: number(Number::Float(1.0)),
    };
    let all = [
        accepts.clone(),
        Difference::Refuses,
        reads.clone(),
        Difference::Reads {
            expected: number(Number::Text("1e9".to_owned())),
            found: Some(Event::Null),
        },
        Difference::Reads { expected: None, found: None },
        places.clone(),
        Difference::Places {
            expected: Some(0..1),
            found: None,
        },
        Difference::TellsNoPlaces,
        writes.clone(),
        Difference::Writes {
            layout: Layout::Compact,
            expected: String::new(),
            found: String::new(),
        },
        Difference::WritesNothing(Layout::Indented),
    ];
    // The value of `TEXT` has six events.
    let cases = [
        (Explained::Accepts(|_, fault| fault.offset == 1), Some(&accepts)),
        (Explained::Accepts(|_, fault| fault.offset == 2), None),
        (Explained::Refuses(|events| events.len() == 6), Some(&Difference::Refuses)),
        (Explained::Refuses(|events| events.len() == 5), None),
        (Explained::ReadsNumber(|text| text == "1e9"), Some(&reads)),
        (Explained::ReadsNumber(|text| text == "1"), None),
        (Explained::Places(|_, expected, found| expected.start == found.start), Some(&places)),
        (Explained::Places(|_, expected, found| expected.end == found.end), None),
        (Explained::Writes(Layout::Indented), Some(&writes)),
    ];
    for (explained, own) in cases {
        let covered: Vec<_> = all
            .iter()
            .filter(|difference| explained.covers(TEXT, &reference::read(TEXT), difference))
            .collect();
        assert_eq!(covered, own.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn only_what_no_departure_explains_is_left() {
    const DEPARTURES: &[Departure] = &[Departure {
        reason: "writes nothing with an indent",
        example: String::new,
        explains: Explained::Writes(Layout::Indented),
    }];
    let parser = Parser {
        write: |text, _| write(text, Layout::Compact),
        departures: DEPARTURES,
        ..FAITHFUL
    };
    assert_eq!(parser.unexplained(TEXT, &reference::read(TEXT)), []);
    let parser = Parser {
        write: |_, _| Some(String::new()),
        ..parser
    };
    let left = parser.unexplained(TEXT, &reference::read(TEXT));
    assert!(matches!(left.as_slice(), [Difference::Writes { layout: Layout::Compact, .. }]), "{left:?}");
}
