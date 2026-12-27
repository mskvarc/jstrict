//! What serde reads into a buffer of its own before it knows what it is for.

use std::{collections::BTreeMap, fmt::Debug};

use jstrict::{Deserializer, Document, NumberBuf, Value, from_str, from_value, json};
use serde::{
    Deserialize,
    de::{
        DeserializeOwned,
        Error,
        IntoDeserializer,
        Visitor,
        value::{MapDeserializer, StrDeserializer},
    },
    forward_to_deserialize_any,
};
use serde_path_to_error::Track;

use crate::{LONG, nested, read, refused};

#[derive(Deserialize, Debug, PartialEq)]
struct Flat {
    #[serde(flatten)]
    inner: Inner,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Inner {
    any: Value,
    number: NumberBuf,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Inner(Inner),
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "tag")]
enum Tagged {
    Inner(Inner),
}

/// A text for each type of this module, with `number` in both fields.
fn text(number: &str) -> String {
    format!(r#"{{"tag":"Inner","any":[{number}],"number":{number}}}"#)
}

/// Checks that each type reads `number` as a number with the text `expected`.
fn assert_read(number: &str, expected: &str) {
    let text = text(number);
    let (Flat { inner: flat }, Untagged::Inner(untagged), Tagged::Inner(tagged)) = (read(&text), read(&text), read(&text));
    for inner in [flat, untagged, tagged] {
        assert_eq!((inner.any.to_string(), inner.number.to_string()), (format!("[{expected}]"), expected.into()));
    }
}

#[test]
fn a_number_keeps_its_value_through_a_buffer() {
    assert_read("7", "7");
    assert_read("-0", "-0");
    assert_read("18446744073709551615", "18446744073709551615");
    assert_read("2.5", "2.5");
    assert_read("1.50", "1.5");
    assert_read("1E2", "100");
}

#[test]
fn a_number_that_the_buffer_does_not_have_keeps_every_digit() {
    for number in [LONG, "0.10000000000000001", "1e400", "-1e-400", "18446744073709551617", "-9223372036854775809"] {
        assert_read(number, number);
    }
    // An `f64` has these integers, so a field of that type can take them.
    assert_read("100000000000000000000", "100000000000000000000");
    assert_read("1000000000000000000000", "1e+21");
}

/// Types that ask for a number of Rust, and one that has nothing to do with the number.
#[derive(Deserialize, Debug, PartialEq)]
struct Typed<T> {
    #[serde(flatten)]
    inner: Field<T>,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Field<T> {
    x: T,
}

/// What a field of the type `T` behind `flatten` reads.
fn flattened<T: DeserializeOwned + Debug + PartialEq>(json: &str) -> T {
    read::<Typed<T>>(&format!(r#"{{"x":{json}}}"#)).inner.x
}

/// The message with which a field of the type `T` behind `flatten` is refused.
fn flattened_refused<T: DeserializeOwned + Debug + PartialEq>(json: &str) -> String {
    refused::<Typed<T>>(&format!(r#"{{"x":{json}}}"#))
}

#[test]
fn a_long_number_that_nobody_reads_does_no_harm() {
    let text = r#"{"x":1.5,"nobody reads this":21.6666666666666667,"nor this":[1e400,18446744073709551617]}"#;
    assert_eq!(read::<Typed<f64>>(text).inner.x.to_bits(), 1.5_f64.to_bits());
}

#[test]
fn a_float_behind_a_buffer_takes_what_an_f64_holds_exactly() {
    assert_eq!(flattened::<f64>("100000000000000000000").to_bits(), 1e20_f64.to_bits());
    assert_eq!(flattened::<f64>("7").to_bits(), 7.0_f64.to_bits());
    for number in ["0.10000000000000001", LONG, "1e400", "18446744073709551617"] {
        let messages = [
            flattened_refused::<f64>(number),
            flattened_refused::<Price<f64>>(number),
            flattened_refused::<Price<Price<f64>>>(number),
            flattened_refused::<Price<Price<Price<f64>>>>(number),
        ];
        for message in messages {
            assert!(message.contains("expected f64, found a number") && message.contains("flatten"), "{message}");
        }
    }
}

/// A newtype struct around a number, as programs have them.
#[derive(Deserialize, Debug, PartialEq)]
struct Price<T>(T);

/// serde makes the `f32` out of the `f64` in the buffer, and jstrict does not see that.
#[test]
fn a_single_behind_a_buffer_is_rounded_twice_and_can_be_infinite() {
    assert!(flattened::<f32>("1e39").is_infinite() && flattened::<f32>("-1e300").is_infinite());
    assert_eq!(flattened::<f32>("1.0000000596046448").to_bits(), 1.0_f32.to_bits());
    assert_eq!(read::<f32>("1.0000000596046448").to_bits(), (1.0_f32 + f32::EPSILON).to_bits());
    refused::<f32>("1e39");
}

#[test]
fn an_integer_type_behind_a_buffer_takes_digits_alone() {
    assert_eq!(flattened::<u64>("18446744073709551615"), u64::MAX);
    for number in ["1.0", "1e3", "-0"] {
        flattened_refused::<u64>(number);
    }
    flattened_refused::<u128>("18446744073709551617");
}

/// The text of the number is in the buffer, and no number of newtype structs may bring it out as a string.
#[test]
fn a_long_number_does_not_become_a_string() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Id(String);

    #[derive(Deserialize, Debug, PartialEq)]
    struct Around(Id);

    #[derive(Deserialize, Debug, PartialEq)]
    struct Two<T>(T);

    type Eight<T> = Two<Two<Two<Two<Two<Two<Two<Two<T>>>>>>>>;

    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Either {
        Text(Around),
        Number(Price),
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Price(NumberBuf);

    flattened_refused::<String>(LONG);
    flattened_refused::<Id>(LONG);
    flattened_refused::<Around>(LONG);
    flattened_refused::<Vec<u8>>(LONG);
    flattened_refused::<BTreeMap<String, String>>(LONG);
    flattened_refused::<Two<BTreeMap<String, String>>>(LONG);
    flattened_refused::<Eight<String>>(LONG);
    flattened_refused::<Two<Eight<String>>>(LONG);
    assert!(format!("{:?}", flattened::<Two<Eight<NumberBuf>>>(LONG)).contains(LONG));
    let Either::Number(Price(number)) = read(LONG) else {
        panic!("a number is no text")
    };
    assert_eq!(number.as_str(), LONG);
}

/// Values of other crates take anything, and maps with keys of any kind too.
#[test]
fn a_type_that_takes_anything_gets_a_long_number_as_a_map_behind_a_buffer_only() {
    assert!(from_str::<ciborium::Value>(LONG).unwrap_err().to_string().contains(LONG));
    assert!(from_str::<ron::Value>(LONG).unwrap_err().to_string().contains(LONG));
    let text = format!(r#"{{"x":{LONG}}}"#);
    let of_cbor = from_str::<Rest<ciborium::Value>>(&text).unwrap().rest;
    let keys = [ciborium::Value::Null, false.into(), 0.into()];
    assert_eq!(of_cbor["x"], ciborium::Value::Map(keys.map(|key| (key, LONG.into())).into()));
    let of_ron = from_str::<Rest<ron::Value>>(&text).unwrap().rest;
    let keys = [ron::Value::Unit, ron::Value::Bool(false), ron::Value::Number(0_u8.into())];
    let text = ron::Value::String(LONG.into());
    assert_eq!(of_ron["x"], ron::Value::Map(keys.into_iter().map(|key| (key, text.clone())).collect()));
}

/// The number is a map in the buffer, and a map whose keys can be null must not take it.
#[test]
fn a_long_number_does_not_become_a_map() {
    /// As many newtype structs as there are around the map in the buffer, so that `T` gets to see its keys.
    type Inside<T> = Price<Price<Price<Price<T>>>>;

    #[derive(Deserialize, Debug, PartialEq)]
    struct M(BTreeMap<Option<String>, String>);

    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Either {
        Map(M),
        Number(NumberBuf),
    }

    flattened_refused::<M>(LONG);
    flattened_refused::<Price<M>>(LONG);
    assert_eq!(read::<Either>(LONG), Either::Number(LONG.parse().unwrap()));
    assert_eq!(read::<Either>(r#"{"a":"b"}"#), Either::Map(M(BTreeMap::from([(Some("a".into()), "b".into())]))));
    flattened_refused::<Inside<M>>(LONG);
    flattened_refused::<Inside<BTreeMap<Option<String>, String>>>(LONG);
    flattened_refused::<Inside<BTreeMap<(), String>>>(LONG);
    flattened_refused::<Inside<BTreeMap<Option<bool>, String>>>(LONG);
    flattened_refused::<Inside<BTreeMap<Option<u8>, String>>>(LONG);
    flattened_refused::<Inside<BTreeMap<Option<String>, BTreeMap<Option<String>, String>>>>(LONG);
    assert!(format!("{:?}", flattened::<Inside<NumberBuf>>(LONG)).contains(LONG));
}

/// The map that stands for a number is no level, so a long number can stand as deep as a short one.
#[test]
fn a_long_number_is_no_level_in_a_buffer() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Any {
        Value(Value),
    }

    for number in ["7", LONG] {
        let deep = |levels: usize| format!("{}{number}{}", "[".repeat(levels), "]".repeat(levels));
        let Any::Value(value) = read(&deep(128));
        assert_eq!(value.to_string(), deep(128));
        refused::<Any>(&deep(129));
    }
}

/// A key that can be null, which only a deserializer of a program has.
struct Nullable(Option<&'static str>);

impl<'de> serde::Deserializer<'de> for Nullable {
    type Error = jstrict::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, jstrict::Error> {
        match self.0 {
            Some(key) => visitor.visit_some(StrDeserializer::new(key)),
            None => visitor.visit_none(),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

impl IntoDeserializer<'_, jstrict::Error> for Nullable {
    type Deserializer = Nullable;

    fn into_deserializer(self) -> Nullable {
        self
    }
}

#[test]
fn a_null_key_alone_is_an_error() {
    let read = |members: &[(Option<&'static str>, &'static str)]| {
        let members = members.iter().map(|(key, value)| (Nullable(*key), *value));
        Value::deserialize(MapDeserializer::new(members)).map(|value| value.to_string())
    };
    assert_eq!(read(&[(Some("a"), "1")]).unwrap(), r#"{"a":"1"}"#);
    for members in [&[(None, "1")][..], &[(Some("a"), "1"), (None, "2")], &[(None, "1"), (Some("a"), "2")]] {
        assert!(read(members).is_err(), "{members:?}");
    }
}

/// A type with every member behind `flatten`.
#[derive(Deserialize, Debug, PartialEq)]
struct Rest<T> {
    #[serde(flatten)]
    rest: BTreeMap<String, T>,
}

/// serde buffers the content of this one only when it comes before the tag.
#[test]
fn an_adjacently_tagged_enum_is_read_in_either_order() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(tag = "t", content = "c")]
    enum Adjacent {
        Value(Value),
    }

    for number in [LONG, "2.5"] {
        for text in [format!(r#"{{"t":"Value","c":[{number}]}}"#), format!(r#"{{"c":[{number}],"t":"Value"}}"#)] {
            let Adjacent::Value(value) = read(&text);
            assert_eq!(value.to_string(), format!("[{number}]"));
        }
    }
    assert_eq!(read::<Adjacent>(r#"{"t":"Value","c":1.50}"#), Adjacent::Value(json!(1.50)));
    let Adjacent::Value(value) = read(r#"{"c":1.50,"t":"Value"}"#);
    assert_eq!(value.to_string(), "1.5");
    let deep = nested(200);
    assert!(from_str::<Adjacent>(&format!(r#"{{"t":"Value","c":{deep}}}"#)).is_ok());
    assert!(from_str::<Adjacent>(&format!(r#"{{"c":{deep},"t":"Value"}}"#)).is_err());
}

#[test]
fn an_error_behind_a_buffer_is_about_the_whole_value() {
    let text = "[\n {\"y\": 1,\n \"x\": \"a\"}]";
    let at = from_str::<Vec<Typed<u8>>>(text).unwrap_err().location().unwrap();
    assert_eq!((at.line(), at.column()), (2, 2));
}

#[test]
fn a_key_that_is_private_to_serde_json_is_an_ordinary_key_in_a_buffer() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Any {
        Value(Value),
    }

    let text = r#"{"$serde_json::private::Number":"7"}"#;
    let Any::Value(value) = read::<Any>(text);
    assert_eq!(value.to_string(), text);
}

#[test]
fn a_buffer_that_a_wrapper_fills_is_trusted_too() {
    let doc = Document::parse(text("2.5")).unwrap();
    let mut track = Track::new();
    let wrapped = serde_path_to_error::Deserializer::new(Deserializer::new(&doc), &mut track);
    for result in [Untagged::deserialize(wrapped), Untagged::deserialize(Deserializer::new(&doc))] {
        let Untagged::Inner(inner) = result.unwrap();
        assert_eq!(inner.any.to_string(), "[2.5]");
    }
}

/// A type that has another format read a text while jstrict reads the type.
#[derive(Debug, PartialEq)]
struct Embedded(Value);

impl<'de> Deserialize<'de> for Embedded {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Embedded, D::Error> {
        let yaml = String::deserialize(deserializer)?;
        serde_yaml_ng::from_str(&yaml).map(Embedded).map_err(Error::custom)
    }
}

#[test]
fn another_format_inside_of_a_type_is_not_trusted() {
    assert_eq!(read::<Embedded>(r#""a: 7""#).0.to_string(), r#"{"a":7}"#);
    assert!(refused::<Embedded>(&format!(r#""a: {LONG}""#)).contains("jstrict"));
    refused::<Embedded>(r#""a: 1.5""#);
}

#[test]
fn another_format_is_not_trusted_after_jstrict_has_read() {
    assert!(from_str::<Flat>(&text("2.5")).is_ok());
    assert!(from_value::<Flat>(&Value::Null).is_err());
    assert!(serde_yaml_ng::from_str::<Value>("a: 1.5").is_err());
    assert!(serde_yaml_ng::from_str::<Flat>("{any: 1.5, number: 1}").is_err());
}
