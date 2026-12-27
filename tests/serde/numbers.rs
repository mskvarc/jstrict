//! The text of numbers between types of the crate.

use std::{collections::BTreeMap, fmt};

use jstrict::{Document, ErrorKind, NumberBuf, Value, from_str, from_value, to_string, to_value};
use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    de::{self, Visitor},
};

use crate::{LONG, nested, parse};

/// Numbers that no integer and no float of Rust gives back with the same text, and two that one does.
const TEXTS: [&str; 10] = [
    "1.50",
    "1E2",
    "1.0",
    "-0",
    "1e400",
    "1.00000000000000000001",
    "18446744073709551617",
    "340282366920938463463374607431768211456",
    LONG,
    "5",
];

/// A type with a number and a value among its fields.
#[derive(Serialize, Deserialize)]
struct Reading {
    exact: NumberBuf,
    any: Value,
    list: Vec<Option<NumberBuf>>,
}

#[test]
fn a_number_keeps_its_text_into_a_value() {
    for text in TEXTS {
        let number: NumberBuf = text.parse().unwrap();
        assert_eq!(to_value(&number).unwrap().to_string(), text);
        assert_eq!(to_value(&*number).unwrap().to_string(), text);
        assert_eq!(to_value(&Document::parse(text).unwrap()).unwrap().to_string(), text);
        let reading = Reading {
            exact: number.clone(),
            any: parse(&format!(r#"[{text},{{"a":{text}}}]"#)),
            list: vec![None, Some(number)],
        };
        let expected = format!(r#"{{"exact":{text},"any":[{text},{{"a":{text}}}],"list":[null,{text}]}}"#);
        assert_eq!(to_value(&reading).unwrap().to_string(), expected);
        assert_eq!(to_string(&reading).unwrap(), expected);
    }
}

#[test]
fn a_number_keeps_its_text_into_a_type_and_back() {
    for text in TEXTS {
        let doc = Document::parse(text).unwrap();
        assert_eq!(from_value::<NumberBuf>(&doc).unwrap().as_str(), text);
        assert_eq!(from_value::<NumberBuf>(&Value::from(&doc)).unwrap().as_str(), text);
        assert_eq!(from_value::<Value>(&doc).unwrap().to_string(), text);
        let reading = format!(r#"{{"exact":{text},"any":[{text},{{"a":{text},"a":[]}}],"list":[null,{text}]}}"#);
        assert_eq!(to_string(&from_str::<Reading>(&reading).unwrap()).unwrap(), reading);
        assert_eq!(to_string(&from_value::<Reading>(&parse(&reading)).unwrap()).unwrap(), reading);
    }
}

/// A float that is read as whatever number is there.
#[derive(PartialEq, Debug)]
struct AnyFloat(f64);

impl<'de> Deserialize<'de> for AnyFloat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<AnyFloat, D::Error> {
        struct Float;

        impl Visitor<'_> for Float {
            type Value = AnyFloat;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a float")
            }

            fn visit_f64<E: de::Error>(self, float: f64) -> Result<AnyFloat, E> {
                Ok(AnyFloat(float))
            }
        }

        deserializer.deserialize_any(Float)
    }
}

#[test]
fn a_type_that_takes_any_number_gets_none_that_is_rounded() {
    assert_eq!(from_str("21.666666666666668"), Ok(AnyFloat(21.666_666_666_666_668)));
    for text in ["21.6666666666666667", LONG, "1.00000000000000000001", "1e-400", "1e400"] {
        assert_eq!(from_str::<AnyFloat>(text).map_err(|error| error.kind()), Err(ErrorKind::Serde), "{text}");
    }
    assert_eq!(from_str("21.6666666666666667"), Ok(21.666_666_666_666_668));
}

/// An enum with several parts under `flatten`, for which serde has a buffer when it writes.
#[test]
fn a_number_keeps_its_text_through_a_buffer_into_a_value() {
    #[derive(Serialize, Deserialize)]
    struct Outer {
        #[serde(flatten)]
        parts: Parts,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(tag = "t")]
    enum Tagged {
        Parts(Parts),
    }

    #[derive(Serialize, Deserialize, Clone)]
    enum Parts {
        Two(NumberBuf, Value),
        Named { number: NumberBuf, value: Value },
        One(NumberBuf),
    }

    for text in TEXTS {
        let number: NumberBuf = text.parse().unwrap();
        let value = parse(&format!(r#"[{text},{{"a":{text}}}]"#));
        let parts = [
            (Parts::Two(number.clone(), value.clone()), format!(r#""Two":[{text},{value}]"#)),
            (
                Parts::Named {
                    number: number.clone(),
                    value: value.clone(),
                },
                format!(r#""Named":{{"number":{text},"value":{value}}}"#),
            ),
            (Parts::One(number), format!(r#""One":{text}"#)),
        ];
        for (parts, expected) in parts {
            assert_eq!(to_string(&Outer { parts: parts.clone() }).unwrap(), format!("{{{expected}}}"));
            assert_eq!(to_string(&Tagged::Parts(parts)).unwrap(), format!(r#"{{"t":"Parts",{expected}}}"#));
        }
    }
    // The buffer goes through the levels of a value one by one.
    let parts = Parts::Two("1".parse().unwrap(), nested(200));
    assert_eq!(to_string(&parts).unwrap().matches('[').count(), 101);
    assert!(to_string(&Outer { parts }).is_err());
}

#[test]
fn members_keep_their_order_and_their_duplicates() {
    let text = r#"{"b":1,"a":[{}],"b":{"b":2,"b":3}}"#;
    assert_eq!(to_value(&parse(text)).unwrap().to_string(), text);
    let spaced = Document::parse(text.replace(',', " ,\n ")).unwrap();
    assert_eq!(to_value(&spaced).unwrap().to_string(), text);
    assert_eq!(to_value(&spaced.root()).unwrap().to_string(), text);
}

#[test]
fn an_escape_in_a_document_is_decoded_once() {
    let doc = Document::parse(r#"["\u0041\\n", {"\"": "\\u0041"}]"#).unwrap();
    assert_eq!(to_value(&doc).unwrap(), Value::from(&doc));
    assert_eq!(to_value(&doc).unwrap().to_string(), r#"["A\\n",{"\"":"\\u0041"}]"#);
    assert_eq!(from_value::<Value>(&doc).unwrap(), Value::from(&doc));
}

#[test]
fn data_with_a_private_name_as_its_key_stays_an_object() {
    for name in [
        "jstrict::Value",
        "$serde_json::private::Number",
        "$serde_json::private::RawValue",
        "$sonic_rs::LazyValue",
    ] {
        for content in [r#""7""#, "7", "[1]", "null", r#""[""#] {
            let text = format!(r#"{{"{name}":{content}}}"#);
            assert_eq!(to_value(&parse(&text)).unwrap().to_string(), text);
            assert_eq!(from_str::<Value>(&text).unwrap().to_string(), text);
            assert_eq!(
                from_str::<BTreeMap<String, Value>>(&text).unwrap(),
                BTreeMap::from([(name.into(), parse(content))])
            );
            let map = BTreeMap::from([(name, parse(content))]);
            assert_eq!(to_value(&map).unwrap().to_string(), text);
        }
    }
}
