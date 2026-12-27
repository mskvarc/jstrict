//! Where the values and the keys of a document stand, by hand, and what it costs to ask for many locations.

use std::{
    ops::Range,
    thread,
    time::{Duration, Instant},
};

use jstrict::{Document, Location, Member, ObjectRef, Span, Value, ValueRef};

/// The bytes of a value.
fn span(value: ValueRef<'_>) -> Range<usize> {
    value.span().unwrap().range()
}

/// The bytes of a member, its key and its value.
fn spans(member: Member<'_>) -> [Range<usize>; 3] {
    [member.span().unwrap(), member.key_span().unwrap(), member.value().span().unwrap()].map(Span::range)
}

/// The line and the column of a value.
fn line_and_column(value: ValueRef<'_>) -> (usize, usize) {
    let location = value.location().unwrap();
    assert_eq!(location.span().range(), span(value));
    (location.line(), location.column())
}

#[test]
fn a_value_stands_where_its_text_does() {
    //          0         1         2         3
    //          0123456789012345678901234567890123456789
    let text = " [ null ,true,[ ], [[]] ,-1.0e2 , \"\\n\"] ";
    let doc = Document::parse(text).unwrap();
    assert_eq!(span(doc.root()), 1..39);
    let items: Vec<_> = doc.root().as_array().unwrap().iter().collect();
    let expected = [3..7, 9..13, 14..17, 19..23, 25..31, 34..38];
    assert!(items.iter().copied().map(span).eq(expected.clone()));
    assert!(
        items
            .iter()
            .map(|item| item.source().unwrap())
            .eq(expected.map(|range| text.get(range).unwrap()))
    );
    assert_eq!(span(items[3].as_array().unwrap().iter().next().unwrap()), 20..22);
    assert_eq!(doc.root().source(), Some(text.trim()));
}

#[test]
fn a_member_stands_from_its_key_to_the_end_of_its_value() {
    //          0         1         2         3
    //          0123456789012345678901234567890123456
    let text = r#"{ "a" : { } ,"":{"b\n":[1 ,2]}, "a":0}"#;
    let doc = Document::parse(text).unwrap();
    let members: Vec<_> = doc.root().as_object().unwrap().members().collect();
    let expected = [[2..11, 2..5, 8..11], [13..30, 13..15, 16..30], [32..37, 32..35, 36..37]];
    assert!(members.iter().copied().map(spans).eq(expected));
    let inner = members[1].value().as_object().unwrap().members().next().unwrap();
    assert_eq!(spans(inner), [17..29, 17..22, 23..29]);
    assert_eq!(text.get(17..22), Some(r#""b\n""#));
    assert_eq!(members[1].value().source(), Some(r#"{"b\n":[1 ,2]}"#));
}

#[test]
fn a_location_names_the_line_and_the_character_in_it() {
    let doc = Document::parse("{\r\n\t\"\u{e9}\u{1d11e}\": \"\u{e9}\", \"b\": [\n1,\n\n  2]\n}\n").unwrap();
    assert_eq!(line_and_column(doc.root()), (1, 1));
    let members: Vec<_> = doc.root().as_object().unwrap().members().collect();
    let keys = members.iter().map(|member| member.key_location().unwrap());
    assert!(keys.map(|at| (at.line(), at.column())).eq([(2, 2), (2, 13)]));
    assert!(members.iter().map(|member| line_and_column(member.value())).eq([(2, 8), (2, 18)]));
    assert!(members[1].value().as_array().unwrap().iter().map(line_and_column).eq([(3, 1), (5, 3)]));
}

#[test]
fn a_value_that_is_in_no_document_has_no_location() {
    let value = Value::parse(r#"{"a": [1], "a": 2}"#).unwrap();
    let object = value.as_object().unwrap();
    for reference in [ValueRef::from(&value), ValueRef::from(object), object.get_last("a").unwrap().into()] {
        assert_eq!((reference.span(), reference.location(), reference.source()), (None, None, None));
    }
    for member in ObjectRef::from(object).members().chain(object.duplicates()) {
        assert_eq!((member.span(), member.key_span(), member.key_location()), (None, None, None));
        assert_eq!(member.value().span(), None);
    }
}

/// An object with few members is scanned, and one with many has an index.
#[test]
fn an_error_about_a_key_names_the_key_or_the_object() {
    for others in [0, 100] {
        let others = (0..others).map(|number| format!(r#", "{number}": null"#)).collect::<Vec<_>>().concat();
        let doc = Document::parse(format!("[\n {{\"tag\": 1,\n  \"tag\": 2, \"tag\": 3{others}}}]")).unwrap();
        let object = doc.root().as_array().unwrap().iter().next().unwrap().as_object().unwrap();
        let line_and_column = |location: Option<Location>| location.map(|at| (at.line(), at.column()));
        for error in [object.get_required("tag").unwrap_err(), object.get_optional("tag").unwrap_err()] {
            assert_eq!(
                (line_and_column(error.first_key_location()), line_and_column(error.location())),
                (Some((2, 3)), Some((3, 3)))
            );
        }
        let error = object.get_required("id").unwrap_err();
        assert_eq!(
            (line_and_column(error.first_key_location()), line_and_column(error.location())),
            (None, Some((2, 2)))
        );
    }
}

/// The line and the column of the item with a number.
type PlaceOf = fn(usize) -> (usize, usize);

/// An array of strings on one line, and one of numbers on a line each, and where their items stand.
fn arrays(items: usize) -> [(String, PlaceOf); 2] {
    [
        (format!("[{}0]", "\"\u{e9}\",".repeat(items)), |number| (1, 2 + 4 * number)),
        (format!("[\n{}0]", "0,\n".repeat(items)), |number| (2 + number, 1)),
    ]
}

#[test]
fn every_item_of_a_long_array_has_its_location_in_any_order() {
    for (text, expected) in arrays(10_000) {
        let doc = Document::parse(&text).unwrap();
        let items: Vec<_> = doc.root().as_array().unwrap().iter().enumerate().collect();
        for &(number, item) in items.iter().rev().chain(&items) {
            assert_eq!(line_and_column(item), expected(number));
        }
    }
}

/// The least time that it takes to ask for the locations of the last 1,000 items, each alone, as an error about each
/// does it.
fn time_at_the_end(text: &str) -> Duration {
    let doc = Document::parse(text).unwrap();
    let items = doc.root().as_array().unwrap();
    let last: Vec<_> = items.iter().skip(items.len() - 1_000).collect();
    let time = || {
        let start = Instant::now();
        assert!(last.iter().all(|item| line_and_column(*item).0 > 0));
        start.elapsed()
    };
    (0..5).map(|_| time()).min().unwrap()
}

/// The long text has 100 times as many bytes, and counting from its start would take more than 100 times as long.
#[test]
fn a_location_in_a_long_text_takes_no_longer_than_one_in_a_short_text() {
    for ((short, _), (long, _)) in arrays(2_000).into_iter().zip(arrays(200_000)) {
        let (short, long) = (time_at_the_end(&short), time_at_the_end(&long));
        assert!(long < 20 * short, "{long:?} against {short:?}");
    }
}

#[test]
fn threads_that_ask_at_the_same_time_get_the_same_locations() {
    let text = format!("[{}0]", "0,\n \"\u{e9}\", ".repeat(20_000));
    let doc = Document::parse(&text).unwrap();
    let expected = |number: usize| match number {
        0 => (1, 2),
        _ if number.is_multiple_of(2) => (1 + number / 2, 7),
        _ => (2 + number / 2, 2),
    };
    thread::scope(|scope| {
        for thread in 0..4 {
            let items = doc.root().as_array().unwrap().iter();
            scope.spawn(move || {
                for (number, item) in items.enumerate().skip(thread * 7).step_by(13) {
                    assert_eq!(line_and_column(item), expected(number));
                }
            });
        }
    });
}
