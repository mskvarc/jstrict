//! `RawValue::parse` and `RawValue::parse_bytes` against `Value::parse`: the same texts, the same errors, and the text of the value as it stands.
//! The constructors that skip the check give the same raw value for a text that the check takes.

use jstrict::{Document, ParseErrorKind, RawValue, Value, json};
use proptest::{prelude::*, sample::select};
#[cfg(debug_assertions)]
use std::panic::catch_unwind;

use crate::limits::{change, texts, value};

/// Checks that every way to make a raw value of `text` has the answer of `Value::parse`, and that the unchecked ways give
/// the text of the value that the check found.
#[expect(unsafe_code, reason = "the constructors that skip the check are unsafe to call")]
fn check(text: &str) {
    let expected = Value::parse(text);
    let borrowed = RawValue::parse(text).map(RawValue::as_str);
    assert_eq!(RawValue::parse_bytes(text.as_bytes()).map(RawValue::as_str), borrowed);
    let owned = Box::<RawValue>::try_from(String::from(text));
    match (borrowed, owned, expected) {
        (Ok(borrowed), Ok(owned), Ok(value)) => {
            assert_eq!((borrowed, owned.as_str()), (text.trim_matches([' ', '\t', '\r', '\n']), borrowed));
            assert!(Value::parse(borrowed).unwrap().is_identical(&value));
            // SAFETY: `RawValue::parse` has returned `borrowed`, which is the value without the whitespace around it.
            let unchecked = unsafe { RawValue::from_str_unchecked(borrowed) };
            // SAFETY: the same text.
            let kept = unsafe { RawValue::from_string_unchecked(String::from(borrowed)) };
            assert_eq!(
                (unchecked.as_str(), unchecked.as_str().as_ptr(), kept.as_str()),
                (borrowed, borrowed.as_ptr(), borrowed)
            );
        }
        (Err(borrowed), Err(owned), Err(expected)) => assert_eq!((&borrowed, &owned), (&expected, &expected), "{text}"),
        (borrowed, owned, expected) => panic!("{borrowed:?}, {owned:?} and {expected:?} for {text}"),
    }
}

proptest! {
    #![proptest_config(texts())]

    #[test]
    fn a_random_text_has_the_answer_of_a_value(
        value in value(),
        change in change(),
        around in select(vec!["", " ", "\t\r\n ", "\u{a0}", "\u{b}"]),
    ) {
        let mut text = format!("{around}{value}{around}");
        check(&text);
        if let Some((place, length, piece)) = change {
            let start = text.floor_char_boundary(text.len() * place / 1000);
            let end = text.floor_char_boundary((start + length).min(text.len()));
            text.replace_range(start..end.max(start), piece);
            check(&text);
        }
    }
}

/// A text of up to 256 bytes is checked in another place than a longer one.
#[test]
fn a_text_of_any_length_has_the_answer_of_a_value() {
    for length in 0..600 {
        let text: String = "0123456789".chars().cycle().take(length).collect();
        check(&format!("\"{text}\""));
        check(&format!("\"{text}\\"));
        check(&format!("\"{text}"));
        check(&format!("[\"{text}\",]"));
        check(&format!("1{text}"));
        check(&" ".repeat(length));
    }
}

#[test]
fn a_text_of_any_depth_has_the_answer_of_a_value() {
    for depth in [1, 63, 64, 65, 127, 128, 129, 1_000, 100_000] {
        let open: String = ["[", r#"{"a":"#, "["].iter().copied().cycle().take(depth).collect();
        let close: String = ["]", "}", "]"]
            .iter()
            .copied()
            .cycle()
            .take(depth)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        check(&format!("{open}1{close}"));
        check(&format!("{open}1{close}]"));
        check(&format!("{open}1{}", close.split_at(1).1));
        check(&format!("{open}1{}", close.replacen(']', "}", 1)));
    }
}

#[test]
fn the_whitespace_around_is_gone_and_that_inside_stays() {
    let text = "\r\n\t [1.50 ,\n{ \"a\\u0062\" : -0 }] \n";
    let raw = RawValue::parse(text).unwrap();
    assert_eq!(raw.as_str(), "[1.50 ,\n{ \"a\\u0062\" : -0 }]");
    let owned: Box<RawValue> = String::from(text).try_into().unwrap();
    assert_eq!(owned.as_str(), raw.as_str());
    let error = RawValue::parse("[1,\n x]").unwrap_err();
    assert_eq!(error.kind(), ParseErrorKind::UnexpectedCharacter);
    assert_eq!((error.location().line(), error.location().column()), (2, 2));
}

#[test]
fn a_string_without_room_to_spare_stays_where_it_is() {
    let text: Box<str> = "[1, 2, 3]".into();
    let place = text.as_ptr();
    let raw: Box<RawValue> = String::from(text).try_into().unwrap();
    assert_eq!((raw.as_str(), raw.as_str().as_ptr()), ("[1, 2, 3]", place));
}

/// Without debug assertions nothing looks at the text, and what a raw value with such a text does is undefined.
#[cfg(debug_assertions)]
#[test]
#[expect(unsafe_code, reason = "the constructors that skip the check are unsafe to call")]
fn a_build_with_debug_assertions_stops_an_unchecked_text_that_is_no_value_alone() {
    for text in ["", " 1", "1 2", "[1,]"] {
        // SAFETY: none. The text is no value alone on purpose, and the assertion stops the call before a raw value exists.
        let borrowed = catch_unwind(|| unsafe { RawValue::from_str_unchecked(text) }.as_str().len());
        assert!(borrowed.is_err(), "{text:?}");
        // SAFETY: none, as above.
        let kept = catch_unwind(|| unsafe { RawValue::from_string_unchecked(String::from(text)) }.as_str().len());
        assert!(kept.is_err(), "{text:?}");
    }
}

#[test]
fn a_part_of_a_document_is_borrowed_as_written_and_a_value_is_written() {
    let doc = Document::parse(r#" { "a" : [ 1.50 , "\u0041" ] } "#).unwrap();
    let part = doc.root().get_required("a").unwrap();
    let raw = part.raw().unwrap();
    assert_eq!((raw.as_str(), raw.as_str().as_ptr()), (part.source().unwrap(), part.source().unwrap().as_ptr()));
    assert_eq!(doc.root().raw().unwrap().as_str(), r#"{ "a" : [ 1.50 , "\u0041" ] }"#);
    assert_eq!(Box::<RawValue>::from(part).as_str(), r#"[ 1.50 , "\u0041" ]"#);
    let value = Value::from(part);
    assert!(
        json!([value.clone()])
            .as_array()
            .is_some_and(|items| items.iter().all(|item| jstrict::ValueRef::from(item).raw().is_none()))
    );
    assert_eq!(Box::<RawValue>::from(&value).as_str(), r#"[1.50,"A"]"#);
    for text in ["null", "true", "-0", "\"a\\n\"", "{}"] {
        assert_eq!(Box::<RawValue>::from(&Value::parse(text).unwrap()).as_str(), text);
    }
}
