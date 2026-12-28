//! A deserializer that rounds for a type that takes any number, because the caller asks for it.

use jstrict::{Deserializer as JsonDeserializer, Document, NumberBuf, RawValue, Value};
use serde::{
    Deserialize,
    Deserializer,
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use std::{collections::BTreeMap, fmt};

/// What a type that takes any number is shown.
#[derive(Debug, PartialEq)]
enum AnyJson {
    Integer(i128),
    Float(f64),
    Other,
}

impl<'de> Deserialize<'de> for AnyJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<AnyJson, D::Error> {
        deserializer.deserialize_any(AnyNumber)
    }
}

/// The visitor of [`AnyJson`].
struct AnyNumber;

impl<'de> Visitor<'de> for AnyNumber {
    type Value = AnyJson;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("anything")
    }

    fn visit_i64<E>(self, integer: i64) -> Result<AnyJson, E> {
        Ok(AnyJson::Integer(integer.into()))
    }

    fn visit_u64<E>(self, integer: u64) -> Result<AnyJson, E> {
        Ok(AnyJson::Integer(integer.into()))
    }

    fn visit_u128<E>(self, integer: u128) -> Result<AnyJson, E> {
        Ok(AnyJson::Integer(integer.try_into().unwrap()))
    }

    fn visit_f64<E>(self, float: f64) -> Result<AnyJson, E> {
        Ok(AnyJson::Float(float))
    }

    fn visit_borrowed_str<E>(self, _text: &'de str) -> Result<AnyJson, E> {
        Ok(AnyJson::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<AnyJson, A::Error> {
        let first = items.next_element()?;
        while items.next_element::<IgnoredAny>()?.is_some() {}
        Ok(first.unwrap_or(AnyJson::Other))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<AnyJson, A::Error> {
        let first = members.next_entry::<IgnoredAny, _>()?;
        while members.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(first.map_or(AnyJson::Other, |(_, value)| value))
    }
}

#[test]
fn a_type_that_takes_any_number_gets_the_nearest_double_if_the_caller_asks_for_it() {
    let long = "122.416294033786585";
    for (text, exact, rounded) in [
        (long, None, Some(AnyJson::Float(122.416_294_033_786_58))),
        ("[122.416294033786585, 1]", None, Some(AnyJson::Float(122.416_294_033_786_58))),
        (r#"{"a":[{"b":122.416294033786585}]}"#, None, Some(AnyJson::Float(122.416_294_033_786_58))),
        (
            "100000000000000000000",
            Some(AnyJson::Integer(100_000_000_000_000_000_000)),
            Some(AnyJson::Float(1e20)),
        ),
        (
            "18446744073709551615",
            Some(AnyJson::Integer(u64::MAX.into())),
            Some(AnyJson::Integer(u64::MAX.into())),
        ),
        ("-7", Some(AnyJson::Integer(-7)), Some(AnyJson::Integer(-7))),
        ("1.50", Some(AnyJson::Float(1.5)), Some(AnyJson::Float(1.5))),
        ("1e-400", None, Some(AnyJson::Float(0.0))),
        ("1e999", None, None),
        ("\"a\"", Some(AnyJson::Other), Some(AnyJson::Other)),
    ] {
        let document = Document::parse(text).unwrap();
        assert_eq!(AnyJson::deserialize(JsonDeserializer::new(&document)).ok(), exact, "{text}");
        assert_eq!(AnyJson::deserialize(JsonDeserializer::new(&document).rounded()).ok(), rounded, "{text}");
    }
}

/// A type whose fields say what they take, and an enum that keeps its content in a buffer of serde.
#[derive(Debug, Deserialize)]
struct Typed<'a> {
    double: f64,
    number: NumberBuf,
    value: Value,
    #[serde(borrow)]
    raw: &'a RawValue,
    position: Position,
}

/// What serde reads twice.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum Position {
    Named(String),
    At(f64, f64),
}

#[test]
fn a_type_that_says_what_it_takes_gets_the_same_with_and_without() {
    let text = r#"{"double":0.10000000000000000001,"number":0.10000000000000000001,"value":[0.10000000000000000001],"raw":0.10000000000000000001,"position":[0.10000000000000000001,2]}"#;
    let document = Document::parse(text).unwrap();
    let rounded = Typed::deserialize(JsonDeserializer::new(&document).rounded()).unwrap();
    assert_eq!((rounded.double, rounded.position), (0.1, Position::At(0.1, 2.0)));
    let exact = "0.10000000000000000001";
    assert_eq!((rounded.number.as_str(), rounded.raw.as_str()), (exact, exact));
    assert_eq!(rounded.value.to_string(), format!("[{exact}]"));
    let short = Document::parse(text.replace("[0.10000000000000000001,2]", "[0.1,2]")).unwrap();
    let plain = Typed::deserialize(JsonDeserializer::new(&short)).unwrap();
    assert_eq!((plain.double, plain.number.as_str()), (0.1, exact));
    let variant = Document::parse(r#"{"At":[1,0.10000000000000000001]}"#).unwrap();
    let any: Result<BTreeMap<String, Vec<AnyJson>>, _> = Deserialize::deserialize(JsonDeserializer::new(&variant).rounded());
    assert_eq!(any.unwrap()["At"], [AnyJson::Integer(1), AnyJson::Float(0.1)]);
}
