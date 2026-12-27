//! Every case of serde's data model as a value.
//!
//! The expected texts follow the way in which `serde_json` represents types, which its documentation and that of serde
//! describe, and are written by hand.

use std::collections::BTreeMap;

use jstrict::{ErrorKind, NumberBuf, Object, Serializer, Str, json, to_string, to_value};
use serde::{
    Serialize,
    Serializer as _,
    ser::{self, SerializeMap, SerializeSeq},
};

use crate::LONG;

/// The text of `value`, after a look at the value itself.
fn text(value: &(impl Serialize + ?Sized)) -> String {
    let text = to_string(value).unwrap();
    assert_eq!(to_value(value).unwrap().to_string(), text);
    text
}

/// Bytes, which only `serialize_bytes` makes, as serde writes a `&[u8]` as a sequence.
struct Bytes(&'static [u8]);

impl Serialize for Bytes {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

#[derive(Serialize)]
struct Unit;

#[derive(Serialize)]
struct Meters(f64);

#[derive(Serialize)]
struct Pair(i8, &'static str);

#[derive(Serialize)]
struct Point {
    y: i32,
    x: i32,
}

#[derive(Serialize)]
enum Shape {
    Empty,
    Circle(u32),
    Line(u32, u32),
    Rectangle { width: u32, height: u32 },
}

#[test]
fn integers_of_every_width_keep_every_digit() {
    assert_eq!(text(&(i8::MIN, i16::MIN, i32::MIN, i64::MIN)), "[-128,-32768,-2147483648,-9223372036854775808]");
    assert_eq!(text(&(u8::MAX, u16::MAX, u32::MAX, u64::MAX)), "[255,65535,4294967295,18446744073709551615]");
    assert_eq!(text(&i128::MIN), "-170141183460469231731687303715884105728");
    assert_eq!(text(&u128::MAX), "340282366920938463463374607431768211455");
}

#[test]
fn a_float_gets_its_shortest_text_and_keeps_the_sign_of_zero() {
    assert_eq!(text(&[1.0, 0.1, -0.0, 1e21, 5e-324]), "[1,0.1,-0,1e+21,5e-324]");
    assert_eq!(text(&[0.1_f32, 16_777_216.0]), "[0.1,16777216]");
}

#[test]
fn a_float_that_is_no_number_is_an_error() {
    for float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(to_value(&[float]).unwrap_err().kind(), ErrorKind::NonFinite);
    }
    assert_eq!(to_string(&Meters(f64::NAN)).unwrap_err().kind(), ErrorKind::NonFinite);
    assert_eq!(to_value(&f32::INFINITY).unwrap_err().kind(), ErrorKind::NonFinite);
}

#[test]
fn booleans_characters_and_strings_are_themselves() {
    assert_eq!(text(&(true, false)), "[true,false]");
    assert_eq!(text(&('é', "a\"b", String::from("\n"))), r#"["é","a\"b","\n"]"#);
    assert_eq!(text("text"), r#""text""#);
}

#[test]
fn bytes_are_an_array_of_numbers() {
    assert_eq!(text(&Bytes(&[0, 7, 255])), "[0,7,255]");
    assert_eq!(text(&Bytes(&[])), "[]");
}

#[test]
fn an_option_is_its_content_or_null() {
    assert_eq!(text(&[Some(1), None]), "[1,null]");
    assert_eq!(text(&()), "null");
    assert_eq!(text(&Unit), "null");
}

#[test]
fn sequences_and_tuples_are_arrays() {
    assert_eq!(text(&vec![1, 2, 3]), "[1,2,3]");
    assert_eq!(text(&Vec::<u8>::new()), "[]");
    assert_eq!(text(&(1, "a", [true])), r#"[1,"a",[true]]"#);
    assert_eq!(text(&Pair(-1, "a")), r#"[-1,"a"]"#);
}

#[test]
fn a_newtype_struct_is_its_content() {
    assert_eq!(text(&Meters(1.5)), "1.5");
}

#[test]
fn a_struct_is_an_object_with_its_fields_in_order() {
    assert_eq!(text(&Point { y: 2, x: 1 }), r#"{"y":2,"x":1}"#);
}

#[test]
fn a_variant_is_its_name_or_an_object_with_its_name_as_the_key() {
    assert_eq!(text(&Shape::Empty), r#""Empty""#);
    assert_eq!(text(&Shape::Circle(2)), r#"{"Circle":2}"#);
    assert_eq!(text(&Shape::Line(1, 2)), r#"{"Line":[1,2]}"#);
    assert_eq!(text(&Shape::Rectangle { width: 3, height: 4 }), r#"{"Rectangle":{"width":3,"height":4}}"#);
}

#[test]
fn a_map_is_an_object_with_every_member_that_was_written() {
    assert_eq!(text(&BTreeMap::from([("b", 1), ("a", 2)])), r#"{"a":2,"b":1}"#);
    let mut twice = Serializer::new().serialize_map(None).unwrap();
    twice.serialize_entry("a", &1).unwrap();
    twice.serialize_entry("a", &2).unwrap();
    assert_eq!(twice.end().unwrap().to_string(), r#"{"a":1,"a":2}"#);
}

/// Keys of the types that become text.
#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct Id(u64);

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
enum Color {
    Red,
}

/// The text of a map with this one key.
fn with_key(key: impl Serialize) -> Result<String, ErrorKind> {
    let mut map = Serializer::new().serialize_map(Some(1)).unwrap();
    map.serialize_entry(&key, &0).map_err(|error| error.kind())?;
    Ok(map.end().unwrap().to_string())
}

#[test]
fn a_key_that_is_a_number_or_a_boolean_becomes_its_text() {
    assert_eq!(with_key(Id(7)).as_deref(), Ok(r#"{"7":0}"#));
    assert_eq!(with_key(i128::MIN).as_deref(), Ok(r#"{"-170141183460469231731687303715884105728":0}"#));
    assert_eq!(with_key(0.5).as_deref(), Ok(r#"{"0.5":0}"#));
    assert_eq!(with_key(true).as_deref(), Ok(r#"{"true":0}"#));
    assert_eq!(with_key('c').as_deref(), Ok(r#"{"c":0}"#));
    assert_eq!(with_key(Color::Red).as_deref(), Ok(r#"{"Red":0}"#));
    assert_eq!(with_key(Str::from("s")).as_deref(), Ok(r#"{"s":0}"#));
    assert_eq!(with_key(Some("s")).as_deref(), Ok(r#"{"s":0}"#));
}

/// A number of the crate keeps its text as a key too, in the value and in the text of a type.
#[test]
fn a_key_that_is_a_number_of_the_crate_keeps_its_text() {
    struct Entry(NumberBuf);

    impl Serialize for Entry {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(Some(2))?;
            map.serialize_entry(&self.0, &0)?;
            map.serialize_entry(&Some(&self.0), &0)?;
            map.end()
        }
    }

    for number in ["1.50", "1e2", "-0", LONG, "123456789012345678901234567890", "1e999"] {
        let expected = format!(r#"{{"{number}":0,"{number}":0}}"#);
        assert_eq!(text(&Entry(number.parse().unwrap())), expected);
    }
}

#[test]
fn any_other_key_is_an_error() {
    for key in [json!(null), json!([]), json!({})] {
        assert_eq!(with_key(&key), Err(ErrorKind::Serde));
    }
    assert_eq!(with_key(()), Err(ErrorKind::Serde));
    assert_eq!(with_key(f64::NAN), Err(ErrorKind::NonFinite));
}

#[test]
fn a_map_that_is_written_out_of_order_is_an_error_and_loses_no_key() {
    let mut map = Serializer::new().serialize_map(None).unwrap();
    assert!(map.serialize_value(&1).is_err());
    map.serialize_key("a").unwrap();
    assert!(map.serialize_key("b").is_err());
    let mut map = Serializer::new().serialize_map(None).unwrap();
    map.serialize_key("a").unwrap();
    assert_eq!(map.end().unwrap_err().kind(), ErrorKind::Serde);
}

/// The same in the text of a type, whatever is wrong with its map.
#[test]
fn a_map_that_is_written_out_of_order_has_no_text() {
    struct Map(&'static [&'static str]);

    impl Serialize for Map {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(None)?;
            for part in self.0 {
                match *part {
                    "value" => map.serialize_value(&1)?,
                    key => map.serialize_key(key)?,
                }
            }
            map.end()
        }
    }

    assert_eq!(text(&Map(&["a", "value", "b", "value"])), r#"{"a":1,"b":1}"#);
    for (parts, message) in [
        (&["value"][..], "a value of a map has no key"),
        (&["a", "value", "value"], "a value of a map has no key"),
        (&["a", "b"], "a key of a map has no value"),
        (&["a"], "the last key of a map has no value"),
        (&["a", "value", "b"], "the last key of a map has no value"),
    ] {
        for error in [to_string(&[Map(parts)]).unwrap_err(), to_value(&[Map(parts)]).unwrap_err()] {
            assert_eq!((error.kind(), error.to_string().as_str()), (ErrorKind::Serde, message), "{parts:?}");
        }
    }
}

#[test]
fn a_wrong_length_does_no_harm() {
    let mut list = Serializer::new().serialize_seq(Some(usize::MAX)).unwrap();
    list.serialize_element(&1).unwrap();
    assert_eq!(list.end().unwrap().to_string(), "[1]");
    let map = Serializer::new().serialize_map(Some(usize::MAX)).unwrap();
    assert_eq!(map.end().unwrap().to_string(), "{}");
}

#[test]
fn an_error_of_a_type_is_passed_on() {
    struct Broken;

    impl Serialize for Broken {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(ser::Error::custom("no text for this"))
        }
    }

    let error = to_value(&[Broken]).unwrap_err();
    assert_eq!((error.kind(), error.to_string().as_str()), (ErrorKind::Serde, "no text for this"));
    assert!(error.location().is_none());
    assert!(error.parse_error().is_none() && error.shape_error().is_none() && error.canonical_error().is_none());
}

/// The representations of enums that serde offers, and a flattened object, which all write to a map of serde's own.
#[test]
fn attributes_of_serde_write_what_their_documentation_says() {
    #[derive(Serialize)]
    #[serde(tag = "type")]
    enum Tagged {
        Text { body: &'static str },
    }

    #[derive(Serialize)]
    #[serde(tag = "t", content = "c")]
    enum Adjacent {
        Text(&'static str),
    }

    #[derive(Serialize)]
    #[serde(untagged)]
    enum Untagged {
        Number(u8),
        Text(&'static str),
    }

    #[derive(Serialize)]
    struct Flat {
        id: u8,
        #[serde(flatten)]
        rest: Object,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<&'static str>,
    }

    assert_eq!(text(&Tagged::Text { body: "a" }), r#"{"type":"Text","body":"a"}"#);
    assert_eq!(text(&Adjacent::Text("a")), r#"{"t":"Text","c":"a"}"#);
    assert_eq!(text(&(Untagged::Number(1), Untagged::Text("a"))), r#"[1,"a"]"#);
    let rest = Object::from([("b", json!([1.50])), ("b", json!({"c": -0}))]);
    let note = None;
    assert_eq!(text(&Flat { id: 1, rest, note }), r#"{"id":1,"b":[1.50],"b":{"c":-0}}"#);
}
