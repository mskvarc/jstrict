//! JSON that is kept as the text that it is.

#[cfg(feature = "serde")]
use jstrict::{Deserializer, Serializer, from_slice, from_str, from_value, to_string, to_value, to_vec};
use jstrict::{Document, ParseErrorKind, RawValue, Value, ValueRef};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;

/// A text that only a raw value keeps.
const SPELLED: &str = "{\"b\" : 1.50,\n\"a\":[ \"\\u0041\",-0 ],\"b\":null}";

/// The same without its whitespace and its escape.
const COMPACT: &str = r#"{"b":1.50,"a":["A",-0],"b":null}"#;

#[test]
fn a_raw_value_takes_the_texts_that_a_value_takes() {
    for text in [
        "",
        " ",
        "null",
        "[1,]",
        "[1] 2",
        "\"\\ud83d\\ude00\"",
        "\"\\ud83d\"",
        "\"\\x\"",
        "\"\t\"",
        "01",
        "-",
        "1e999",
        "{\"a\":1,\"a\":2}",
        "{\"a\" 1}",
        "\u{feff}1",
        "[[[\n",
        SPELLED,
    ] {
        let expected = Value::parse(text).err();
        assert_eq!(RawValue::parse(text).err(), expected, "{text}");
        assert_eq!(RawValue::parse_bytes(text.as_bytes()).err(), expected, "{text}");
        assert_eq!(Box::<RawValue>::try_from(text.to_owned()).err(), expected, "{text}");
    }
    let expected = Value::parse(b"[1,\n\"\xff\"]").unwrap_err();
    assert_eq!(
        (expected.kind(), expected.location().line(), expected.location().column()),
        (ParseErrorKind::InvalidUtf8, 2, 2)
    );
    assert_eq!(RawValue::parse_bytes(b"[1,\n\"\xff\"]").unwrap_err(), expected);
}

#[test]
fn a_raw_value_is_the_text_of_its_value() {
    for around in ["", " ", "\r\n\t"] {
        let text = [around, SPELLED, around].concat();
        let raw = RawValue::parse(&text).unwrap();
        assert_eq!((raw.as_str(), raw.as_ref(), raw.to_string().as_str()), (SPELLED, SPELLED, SPELLED));
        assert_eq!(Box::<RawValue>::try_from(text.clone()).unwrap().as_str(), SPELLED);
        let document = Document::parse(&text).unwrap();
        for value in document.walk() {
            assert_eq!(value.raw().map(RawValue::as_str), value.source());
        }
        assert_eq!(document.root().raw().map(RawValue::as_str), Some(SPELLED));
    }
    assert!(ValueRef::from(&Value::Null).raw().is_none());
}

#[test]
fn a_raw_value_can_be_owned_and_shared() {
    let document = Document::parse(SPELLED).unwrap();
    let raw = document.root().raw().unwrap();
    let owned: Box<RawValue> = raw.into();
    let copy = Clone::clone(&owned);
    assert_eq!([owned.as_str(), raw.to_owned().as_str(), copy.as_str()], [SPELLED; 3]);
    #[cfg(target_has_atomic = "ptr")]
    assert_eq!([Arc::<RawValue>::from(raw).as_str(), Arc::<RawValue>::from(owned).as_str()], [SPELLED; 2]);
    let value = Value::from(&document);
    let from_value = [Box::<RawValue>::from(document.root()), (&value).into(), ValueRef::from(&value).into()];
    assert_eq!(from_value.each_ref().map(|raw| raw.as_str()), [SPELLED, COMPACT, COMPACT]);
}

#[test]
#[expect(unsafe_code, reason = "the constructors that skip the check are unsafe to call")]
fn an_unchecked_raw_value_has_the_text_that_it_got() {
    assert_eq!(RawValue::parse(SPELLED).map(RawValue::as_str), Ok(SPELLED));
    // SAFETY: `SPELLED` is one JSON value with nothing around it, which the line above has found.
    let borrowed: &'static RawValue = unsafe { RawValue::from_str_unchecked(SPELLED) };
    assert_eq!((borrowed.as_str(), borrowed.as_str().as_ptr()), (SPELLED, SPELLED.as_ptr()));
    // SAFETY: the same text.
    let owned: Box<RawValue> = unsafe { RawValue::from_string_unchecked(String::from(SPELLED)) };
    assert_eq!(owned.as_str(), SPELLED);
}

/// A type with a part that it keeps as it is.
#[cfg(feature = "serde")]
#[derive(Serialize, Deserialize)]
struct Holder<T> {
    held: T,
}

/// A type that reads its field out of a buffer of serde.
#[cfg(feature = "serde")]
#[derive(Deserialize)]
struct Outer {
    #[serde(flatten)]
    inner: Holder<Box<RawValue>>,
}

/// The text of an object that holds `json`.
#[cfg(feature = "serde")]
fn holder(json: &str) -> String {
    format!(r#"{{"held":{json}}}"#)
}

#[cfg(feature = "serde")]
#[test]
fn a_raw_value_keeps_its_text_through_a_type() {
    let text = holder(SPELLED);
    let document = Document::parse(&text).unwrap();
    for read in [from_str(&text), from_slice(text.as_bytes()), from_value(&document)] {
        let read: Holder<Box<RawValue>> = read.unwrap();
        assert_eq!(read.held.as_str(), SPELLED);
        assert_eq!((to_string(&read).unwrap(), to_vec(&read).unwrap()), (text.clone(), text.clone().into_bytes()));
        #[cfg(feature = "std")]
        assert!(jstrict::to_writer(Vec::new(), &read).is_ok());
    }
    let borrowed = <&RawValue>::deserialize(Deserializer::new(&document)).unwrap();
    assert_eq!(borrowed.as_str().as_ptr(), document.source().as_ptr());
    assert_eq!(to_string(borrowed).unwrap(), text);
}

#[cfg(feature = "serde")]
#[test]
fn everybody_else_gets_the_value_of_a_raw_value() {
    let raw = RawValue::parse(SPELLED).unwrap();
    assert_eq!(to_value(raw).unwrap().to_string(), COMPACT);
    assert_eq!(raw.serialize(Serializer::new()).unwrap().to_string(), COMPACT);
    let read: Holder<Box<RawValue>> = from_value(&Value::parse(holder(SPELLED)).unwrap()).unwrap();
    assert_eq!(read.held.as_str(), COMPACT);

    let cbor = |value: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = Vec::new();
        value(&mut bytes);
        bytes
    };
    let raw = RawValue::parse("[ 1.50, \"\\u0041\", {\"a\" :null} ]").unwrap();
    let value = Value::parse(raw.as_str()).unwrap();
    let written = cbor(&|bytes| ciborium::into_writer(raw, bytes).unwrap());
    assert_eq!(written, cbor(&|bytes| ciborium::into_writer(&value, bytes).unwrap()));
    let read: Box<RawValue> = ciborium::from_reader(&*written).unwrap();
    assert_eq!(read.as_str(), ciborium::from_reader::<Value, _>(&*written).unwrap().to_string());
    assert_eq!(read.as_str(), r#"[1.5,"A",{"a":null}]"#);

    let read: Outer = from_str(&holder("[ 1.50 , 2 ]")).unwrap();
    assert_eq!(read.inner.held.as_str(), "[1.5,2]");
}
