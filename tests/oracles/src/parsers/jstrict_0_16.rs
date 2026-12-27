//! The jstrict before 1.0, which keeps everything that 1.0 keeps: number text, all members, their order, and the place of
//! each value.

use std::{ops::Range, slice::Iter};

use jstrict_0_16::{Parse, Print, Value, object::Entry, parse::parse_slice_value};

use crate::{
    difference::{Departure, Explained},
    event::{Event, Number, Reading},
    layout::Layout,
    parsers::{Keeps, Parser},
    reference::FaultKind,
};

/// The bytes of an escape such as `\\u00e9`.
const ESCAPED_UNIT: usize = 6;

/// jstrict 0.16.2 behind the interface.
pub const PARSER: Parser = Parser {
    name: "jstrict 0.16",
    read,
    fault: |_| None,
    write,
    keeps: Keeps::Everything,
    departures: &DEPARTURES,
};

/// Where jstrict 0.16.2 differs from the reference.
const DEPARTURES: [Departure; 3] = [
    Departure {
        reason: "joins the halves of a surrogate pair with simple escapes between them, where RFC 8259 section 7 wants the two escapes side by side",
        example: || r#""\uD800\n\uDC00""#.to_owned(),
        explains: Explained::Accepts(|text, fault| fault.kind == FaultKind::LoneSurrogate && text.get(fault.offset..).is_some_and(has_split_pair)),
    },
    Departure {
        reason: "ends an empty object where it starts",
        example: || "[{}, 1]".to_owned(),
        explains: Explained::Places(|text, expected, found| is_empty_object(text, expected) && *found == (expected.start..expected.start)),
    },
    Departure {
        reason: "lays a short array or object out on one line, where jstrict 1.0 gives each item a line",
        example: || r#"["a"]"#.to_owned(),
        explains: Explained::Writes(Layout::Indented),
    },
];

/// Whether `text` starts with the escape of a high surrogate, one or more simple escapes, and the escape of a low one.
fn has_split_pair(text: &[u8]) -> bool {
    let mut rest = text.get(ESCAPED_UNIT..).unwrap_or_default();
    let mut between = 0;
    while let [b'\\', b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't', behind @ ..] = rest {
        rest = behind;
        between += 1;
    }
    between > 0 && matches!(rest, [b'\\', b'u', b'd' | b'D', b'c'..=b'f' | b'C'..=b'F', ..])
}

/// Whether the bytes at `place` are an object without members.
fn is_empty_object(text: &[u8], place: &Range<usize>) -> bool {
    match text.get(place.clone()) {
        Some([b'{', inside @ .., b'}']) => inside.iter().all(u8::is_ascii_whitespace),
        Some(_) | None => false,
    }
}

/// Reads a text through both of its entry points, with and without the places of the values.
fn read(text: &[u8]) -> Option<Reading> {
    let alone = parse_slice_value(text).ok();
    let mapped = Value::parse_slice(text).ok();
    // `==` of the values themselves recurses.
    let events_alone = alone.as_ref().map(events);
    let events_mapped = mapped.as_ref().map(|(value, _)| events(value));
    assert_eq!(events_alone, events_mapped, "the entry points of jstrict 0.16 disagree");
    let (value, map) = mapped.as_ref()?;
    let fragments = value.traverse().zip(map.iter());
    let spans = fragments
        .filter(|((_, fragment), _)| !fragment.is_entry())
        .map(|(_, (_, entry))| entry.span.start..entry.span.end)
        .collect();
    Some(Reading {
        events: events_mapped?,
        spans: Some(spans),
    })
}

/// Reads a text and writes its value.
fn write(text: &[u8], layout: Layout) -> Option<String> {
    let value = parse_slice_value(text).ok()?;
    Some(match layout {
        Layout::Compact => value.compact_print().to_string(),
        Layout::Indented => value.pretty_print().to_string(),
    })
}

/// An array or object whose items are still being recorded.
enum Open<'a> {
    /// The items to come.
    Array(Iter<'a, Value>),
    /// The members to come.
    Object(Iter<'a, Entry>),
}

/// The walk through a value of any depth.
fn events(root: &Value) -> Vec<Event> {
    let mut events = Vec::new();
    let mut open = Vec::new();
    let mut next = Some(root);
    loop {
        match next.take() {
            Some(Value::Null) => events.push(Event::Null),
            Some(Value::Boolean(value)) => events.push(Event::Bool(*value)),
            Some(Value::Number(number)) => events.push(Event::Number(Number::Text(number.as_str().to_owned()))),
            Some(Value::String(string)) => events.push(Event::String(string.to_string())),
            Some(Value::Array(items)) => {
                events.push(Event::StartArray);
                open.push(Open::Array(items.iter()));
            }
            Some(Value::Object(members)) => {
                events.push(Event::StartObject);
                open.push(Open::Object(members.iter()));
            }
            None => {}
        }
        match open.last_mut() {
            None => return events,
            Some(Open::Array(items)) => next = items.next(),
            Some(Open::Object(members)) => {
                next = members.next().map(|member| {
                    events.push(Event::Key(member.key.to_string()));
                    &member.value
                });
            }
        }
        if next.is_none() {
            events.push(match open.pop() {
                Some(Open::Array(_)) => Event::EndArray,
                Some(Open::Object(_)) | None => Event::EndObject,
            });
        }
    }
}
