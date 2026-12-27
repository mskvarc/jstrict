//! A reader gives the tokens of what a parse with the same options gives, or its error. Whatever is called in between, a raw value
//! is one of the document, and nothing panics after an error.
#![no_main]

use jstrict::{Array, Object, ParseError, ParseOptions, RawValue, Reader, Str, Token, Value};
use libfuzzer_sys::{
    arbitrary::{self, Arbitrary},
    fuzz_target,
};
use std::mem;

/// A text, the options to read it with, and what is called while it is read.
#[derive(Arbitrary, Debug)]
struct Input<'a> {
    /// The limit of the levels.
    depth: Option<u8>,
    /// The limit of the values.
    values: Option<u8>,
    /// Whether a duplicate key is an error.
    unique: bool,
    /// One call for each byte.
    calls: &'a [u8],
    /// The text.
    text: &'a [u8],
}

/// A container that is not closed yet.
enum Open {
    /// An array.
    Array(Array),
    /// An object, and the key of the next member.
    Object(Object, Option<Str>),
}

/// The value that the tokens of `reader` stand for, or `None` if they do not fit together.
fn value_of(reader: Reader<'_>) -> Result<Option<Value>, ParseError> {
    let (mut open, mut root) = (Vec::new(), None);
    for token in reader {
        let value = match (token?, open.last_mut()) {
            (Token::Null, _) => Value::Null,
            (Token::Bool(bool), _) => bool.into(),
            (Token::Number(number), _) => number.into(),
            (Token::String(string), _) => string.into(),
            (Token::Key(key), Some(Open::Object(_, next @ None))) => {
                *next = Some(key.into());
                continue;
            }
            (Token::StartArray, _) => {
                open.push(Open::Array(Array::new()));
                continue;
            }
            (Token::StartObject, _) => {
                open.push(Open::Object(Object::new(), None));
                continue;
            }
            (Token::EndArray, Some(Open::Array(array))) => {
                let array = mem::take(array);
                open.pop();
                array.into()
            }
            (Token::EndObject, Some(Open::Object(object, None))) => {
                let object = mem::take(object);
                open.pop();
                object.into()
            }
            _ => return Ok(None),
        };
        let has_a_place = match open.last_mut() {
            Some(Open::Array(array)) => {
                array.push(value);
                true
            }
            Some(Open::Object(object, key)) => key.take().map(|key| object.push(key, value)).is_some(),
            None => root.replace(value).is_none(),
        };
        if !has_a_place {
            return Ok(None);
        }
    }
    Ok(root)
}

fuzz_target!(|input: Input<'_>| {
    let Input {
        depth,
        values,
        unique,
        calls,
        text,
    } = input;
    let mut options = ParseOptions::new();
    if let Some(depth) = depth {
        options = options.max_depth(depth.into());
    }
    if let Some(values) = values {
        options = options.max_values(values.into());
    }
    if unique {
        options = options.reject_duplicate_keys();
    }
    let document = options.parse_document(text);
    let read = value_of(options.reader_from_bytes(text));
    match (&document, &read) {
        (Ok(document), Ok(value)) => assert!(value.as_ref().is_some_and(|value| value.is_identical(document)), "{document} and {value:?}"),
        (document, read) => assert_eq!(document.as_ref().err(), read.as_ref().err()),
    }

    let mut reader = options.reader_from_bytes(text);
    let (mut error, mut ended) = (None, false);
    let mut last = (reader.span(), reader.path());
    for call in calls {
        if error.is_some() {
            assert_eq!((reader.span(), reader.path()), last);
        }
        assert_eq!(reader.depth(), reader.path().matches('/').count());
        match call % 6 {
            0 | 1 => match reader.next() {
                Some(Ok(_)) => {
                    assert!(error.is_none() && !ended);
                    last = (reader.span(), reader.path());
                }
                Some(Err(first)) => assert!(error.replace(first).is_none() && !ended),
                None => ended = true,
            },
            2 => match reader.read_raw() {
                Ok(raw) => {
                    assert!(error.is_none());
                    assert_eq!(RawValue::parse(raw.as_str()).map(RawValue::as_str), Ok(raw.as_str()));
                    last = (reader.span(), reader.path());
                }
                Err(again) => {
                    if error.is_none() {
                        // It has read the tokens in front of the fault.
                        last = (reader.span(), reader.path());
                    }
                    assert_eq!(*error.get_or_insert_with(|| again.clone()), again);
                }
            },
            3 => assert!(text.get(reader.span().range()).is_some()),
            4 => {
                let (path, location) = (reader.path(), reader.location());
                assert!(path.is_empty() || path.starts_with('/'));
                assert_eq!(location.span(), reader.span());
            }
            // It moves to another place.
            _ => reader = *Box::new(reader),
        }
    }
    match (error, document) {
        (Some(error), document) => assert_eq!(document.err(), Some(error)),
        (None, Ok(_)) => assert!(reader.all(|token| token.is_ok())),
        (None, Err(expected)) => assert_eq!(reader.find_map(Result::err), Some(expected)),
    }
});
