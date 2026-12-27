//! This jstrict, read through each of its entry points and both of its representations.

use std::{
    hash::{BuildHasher, RandomState},
    ops::Range,
};

use jstrict::{
    Document,
    Location,
    ParseError,
    ParseErrorKind,
    ParseOptions,
    Span,
    Value,
    ValueRef,
    View,
    canonical,
    iter::{ArrayRefIter, ObjectRefMembers},
};

use crate::{
    event::{Event, Number, Reading},
    layout::Layout,
    parsers::{Keeps, Parser},
    reference::{Fault, FaultKind, Limits, path_of_fault},
};

/// jstrict behind the interface.
pub const PARSER: Parser = Parser {
    name: "jstrict",
    read: |text| read_within(text, Limits::default()).ok(),
    fault: |text| read_within(text, Limits::default()).err(),
    write,
    keeps: Keeps::Everything,
    departures: &[],
};

/// Reads a text that jstrict may refuse for `limits` too.
///
/// A value, a document, a document that keeps the buffer of the text, and the copy of a document have to say the same.
///
/// # Errors
///
/// The first fault.
///
/// # Panics
///
/// Panics if two of them do not agree, and if the line, the column or the path of an error is not that of its bytes.
pub fn read_within(text: &[u8], limits: Limits) -> Result<Reading, Fault> {
    let mut options = ParseOptions::new();
    if let Some(levels) = limits.levels {
        options = options.max_depth(levels);
    }
    if let Some(values) = limits.values {
        options = options.max_values(values);
    }
    if limits.unique_keys {
        options = options.reject_duplicate_keys();
    }
    let value = match options.parse_value(text) {
        Ok(value) => value,
        Err(error) => {
            assert_eq!(options.parse_document(text).map(|_| ()), Err(error.clone()));
            assert_eq!(options.parse_document_owned(text).map(|_| ()), Err(error.clone()));
            return Err(fault(text, limits, &error));
        }
    };
    // A document that refuses the text now shows as a fault that the reference does not have.
    let document = options.parse_document(text).map_err(|error| fault(text, limits, &error))?;
    let owned = options.parse_document_owned(text).map_err(|error| fault(text, limits, &error))?;
    let reading = walk(document.root());
    let copy = document.root().to_value();
    let (value, copy) = (walk(ValueRef::from(&value)), walk(ValueRef::from(&copy)));
    assert!(
        value.events == reading.events && copy.events == reading.events && walk(owned.root()) == reading,
        "the readings of {:?} differ",
        String::from_utf8_lossy(text)
    );
    Ok(reading)
}

/// Whether two texts hold equal values, or `None` if one of them is refused.
///
/// # Panics
///
/// Panics if a value and a document of one text do not agree, if the order of the two makes a difference, or if equal
/// values have different hashes.
#[must_use]
pub fn equal(left: &[u8], right: &[u8]) -> Option<bool> {
    let values = (Value::parse(left).ok()?, Value::parse(right).ok()?);
    let documents = (Document::parse(left).ok()?, Document::parse(right).ok()?);
    let equal = values.0 == values.1;
    let answers = [
        values.1 == values.0,
        documents.0 == documents.1,
        documents.1 == documents.0,
        values.0 == documents.1,
        documents.0 == values.1,
    ];
    let names = || format!("{} == {}", String::from_utf8_lossy(left), String::from_utf8_lossy(right));
    assert_eq!(answers, [equal; 5], "{}", names());
    let hasher = RandomState::new();
    let hash = hasher.hash_one(&values.0);
    assert_eq!(hash, hasher.hash_one(&documents.0), "{}", names());
    assert_eq!(hasher.hash_one(&values.1), hasher.hash_one(&documents.1), "{}", names());
    assert!(!equal || hash == hasher.hash_one(&values.1), "the hashes of {}", names());
    Some(equal)
}

/// The canonical form of a text, or `None` if the text is refused or has none.
///
/// # Panics
///
/// Panics if the value and the document of the text do not agree, or if the canonical form is not its own canonical form.
#[must_use]
pub fn canonical(text: &[u8]) -> Option<String> {
    let value = canonical::to_string(&Value::parse(text).ok()?).ok();
    let document = canonical::to_string(&Document::parse(text).ok()?).ok();
    assert_eq!(value, document, "{}", String::from_utf8_lossy(text));
    let again = canonical::to_string(&Value::parse(value.as_ref()?).ok()?).ok();
    assert_eq!(value, again, "{}", String::from_utf8_lossy(text));
    value
}

/// What `error` says of `text`, which was read within `limits`, in the terms of the reference.
fn fault(text: &[u8], limits: Limits, error: &ParseError) -> Fault {
    let offset = error.location().span().start();
    assert_place(text, error.location());
    let path = Some(error.location().path_in(text));
    assert_eq!(path, path_of_fault(text, limits), "{:?}", String::from_utf8_lossy(text));
    let kind = match error.kind() {
        ParseErrorKind::UnexpectedEnd => FaultKind::UnexpectedEnd,
        ParseErrorKind::UnexpectedCharacter => FaultKind::Unexpected,
        ParseErrorKind::InvalidUtf8 => FaultKind::InvalidUtf8,
        ParseErrorKind::InvalidEscape => FaultKind::InvalidEscape,
        ParseErrorKind::LoneSurrogate => FaultKind::LoneSurrogate,
        ParseErrorKind::DepthLimit => FaultKind::DepthLimit,
        ParseErrorKind::ValueLimit => FaultKind::ValueLimit,
        ParseErrorKind::DuplicateKey => {
            let first = error.first_key_location();
            if let Some(first) = first {
                assert_place(text, first);
                assert_eq!(Some(first.path_in(text)), path, "{:?}", String::from_utf8_lossy(text));
            }
            FaultKind::DuplicateKey {
                first: first.map(|first| first.span().start()),
            }
        }
        other @ (ParseErrorKind::InputTooLarge | _) => {
            assert_eq!(other, ParseErrorKind::UnexpectedEnd, "the reference has no such fault");
            FaultKind::UnexpectedEnd
        }
    };
    Fault { kind, offset }
}

/// Asserts that the line, the column and the bytes of a place say the same.
fn assert_place(text: &[u8], place: Location) {
    let Range { start, end } = place.span().range();
    assert!(start <= end && end <= text.len(), "{place:?} is not in the text");
    let before = String::from_utf8_lossy(&text[..start]);
    let line = before.rsplit('\n').next().unwrap_or_default();
    assert_eq!((place.line(), place.column()), (before.split('\n').count(), line.chars().count() + 1));
}

/// Reads a text and writes its value.
///
/// # Panics
///
/// Panics if the text that a value and a document of it are written with is not the same.
fn write(text: &[u8], layout: Layout) -> Option<String> {
    let (value, document) = (Value::parse(text).ok()?, Document::parse(text).ok()?);
    let (of_value, of_document) = match layout {
        Layout::Compact => (value.to_string(), document.to_string()),
        Layout::Indented => (format!("{value:#}"), format!("{document:#}")),
    };
    assert!(of_value == of_document, "a value has the text {of_value:?}, and a document {of_document:?}");
    Some(of_value)
}

/// An array or object whose items are still being recorded.
enum Open<'a> {
    /// The items to come.
    Array(ArrayRefIter<'a>),
    /// The members to come.
    Object(ObjectRefMembers<'a>),
}

/// The walk through a value of any depth, and the places of what is in it if the value knows them.
fn walk(root: ValueRef<'_>) -> Reading {
    let mut events = Vec::new();
    let mut spans: Option<Vec<Range<usize>>> = root.span().map(|_| Vec::new());
    let mut add_span = |span: Option<Span>| {
        if let (Some(spans), Some(span)) = (&mut spans, span) {
            spans.push(span.range());
        }
    };
    let mut open = Vec::new();
    let mut next = Some(root);
    loop {
        if let Some(value) = next {
            add_span(value.span());
            match value.view() {
                View::Null => events.push(Event::Null),
                View::Bool(value) => events.push(Event::Bool(value)),
                View::Number(number) => events.push(Event::Number(Number::Text(number.as_str().to_owned()))),
                View::String(string) => events.push(Event::String(string.to_owned())),
                View::Array(items) => {
                    events.push(Event::StartArray);
                    open.push(Open::Array(items.iter()));
                }
                View::Object(object) => {
                    events.push(Event::StartObject);
                    open.push(Open::Object(object.members()));
                }
            }
        }
        next = match open.last_mut() {
            None => return Reading { events, spans },
            Some(Open::Array(items)) => items.next(),
            Some(Open::Object(members)) => members.next().map(|member| {
                add_span(member.key_span());
                events.push(Event::Key(member.key().to_owned()));
                member.value()
            }),
        };
        if next.is_none() {
            events.push(match open.pop() {
                Some(Open::Array(_)) => Event::EndArray,
                Some(Open::Object(_)) | None => Event::EndObject,
            });
        }
    }
}
