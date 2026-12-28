//! Every case of serde's data model from a value and from a document.

use std::{
    borrow::Cow,
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    f64::consts::PI,
    fmt,
};

use jstrict::{Array, Document, Kind, NumberBuf, Object, Str, Value, from_str, from_value, json, to_value};
use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
};

use crate::{parse, read, refused};

/// A short number behind enough other text is converted in one step, and that step has to look at the range too.
#[test]
fn a_float_type_has_no_number_past_its_range_wherever_the_number_stands() {
    assert_eq!(read::<Vec<f32>>("[0.25, 0.5, 0.75, 1e38, -1e38]"), [0.25, 0.5, 0.75, 1e38, -1e38]);
    assert_eq!(read::<Vec<f64>>("[0.25, 0.5, 0.75, 1e39, -1e308]"), [0.25, 0.5, 0.75, 1e39, -1e308]);
    for number in ["1e39", "-1e39", "3.5e38", "1e309"] {
        refused::<Vec<f32>>(&format!("[0.25, 0.5, 0.75, {number}]"));
    }
    for number in ["1e309", "-1e309", "1.8e308"] {
        refused::<Vec<f64>>(&format!("[0.25, 0.5, 0.75, {number}]"));
    }
}

#[test]
fn an_integer_type_reads_a_number_of_its_range_by_its_value() {
    assert_eq!(read::<(i8, i16, i32)>("[-128,-32768,-2147483648]"), (i8::MIN, i16::MIN, i32::MIN));
    assert_eq!(read::<(u8, u16, u32)>("[255,65535,4294967295]"), (u8::MAX, u16::MAX, u32::MAX));
    assert_eq!(read::<(i64, u64)>("[-9223372036854775808,18446744073709551615]"), (i64::MIN, u64::MAX));
    assert_eq!(read::<i128>("-170141183460469231731687303715884105728"), i128::MIN);
    assert_eq!(read::<u128>("340282366920938463463374607431768211455"), u128::MAX);
    assert_eq!(read::<u128>("18446744073709551617"), 18_446_744_073_709_551_617);
    assert_eq!(read::<Vec<u64>>("[1.0,1e3,-0,2.50e1,0e999]"), [1, 1000, 0, 25, 0]);
    assert_eq!(read::<Vec<i8>>("[-1.0,-0.1e2]"), [-1, -10]);
}

#[test]
fn an_integer_type_refuses_every_other_number() {
    for text in ["1.5", "-1", "256", "1e3", "1e-1", "1e400", "18446744073709551617", "1.00000000000000000001"] {
        refused::<u8>(text);
    }
    refused::<i64>("9223372036854775808");
    refused::<i128>("340282366920938463463374607431768211456");
    refused::<u128>("340282366920938463463374607431768211456");
    refused::<u64>(r#""1""#);
}

#[test]
fn a_float_type_reads_the_nearest_number() {
    assert_eq!(read::<Vec<f64>>("[1,0.1,1e30]"), [1.0, 0.1, 1e30]);
    // RFC 8259 section 6 names this number as one with more digits than a double has.
    assert_eq!(read::<f64>("3.141592653589793238462643383279").to_bits(), PI.to_bits());
    assert_eq!(read::<f64>("9007199254740993").to_bits(), 9_007_199_254_740_992_f64.to_bits());
    assert!(read::<f64>("-0").is_sign_negative());
    // Rounded to a double first, this would be the tie between two singles and become 1.
    assert_eq!(read::<f32>("1.00000005960464477540").to_bits(), (1.0_f32 + f32::EPSILON).to_bits());
}

#[test]
fn a_number_past_the_range_of_a_float_type_is_an_error_that_names_it() {
    assert!(refused::<f64>("1e400").contains("1e400"));
    assert!(refused::<f64>("-1e400").contains("-1e400"));
    assert!(refused::<f32>("1e39").contains("1e39"));
}

#[test]
fn booleans_characters_and_strings_are_read_as_themselves() {
    assert_eq!(read::<[bool; 2]>("[true,false]"), [true, false]);
    assert_eq!(read::<(char, String)>(r#"["\u00e9","a\"b"]"#), ('é', String::from("a\"b")));
    refused::<char>(r#""ab""#);
    refused::<bool>("1");
    refused::<String>("1");
    refused::<String>("null");
}

#[test]
fn a_string_is_borrowed_from_a_document_and_from_a_value() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Order<'a> {
        id: &'a str,
        #[serde(borrow)]
        note: Cow<'a, str>,
        raw: &'a [u8],
    }

    let text = r#"{"id":"a7","note":"\n","raw":"b"}"#;
    let (doc, value) = (Document::parse(text).unwrap(), parse(text));
    let order: Order<'_> = from_value(&doc).unwrap();
    assert_eq!((order.id, &*order.note, order.raw), ("a7", "\n", &b"b"[..]));
    assert!(matches!(order.note, Cow::Borrowed(_)));
    assert_eq!(from_value::<Order<'_>>(&value).unwrap(), order);
}

#[test]
fn bytes_come_from_an_array_of_numbers_and_from_a_string() {
    struct Bytes(Vec<u8>);

    impl<'de> Deserialize<'de> for Bytes {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Bytes, D::Error> {
            struct BytesVisitor;

            impl<'de> Visitor<'de> for BytesVisitor {
                type Value = Bytes;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("bytes")
                }

                fn visit_str<E>(self, text: &str) -> Result<Bytes, E> {
                    Ok(Bytes(text.into()))
                }

                fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Bytes, A::Error> {
                    let mut bytes = Vec::with_capacity(items.size_hint().unwrap());
                    while let Some(byte) = items.next_element()? {
                        bytes.push(byte);
                    }
                    Ok(Bytes(bytes))
                }
            }

            deserializer.deserialize_byte_buf(BytesVisitor)
        }
    }

    assert_eq!(from_value::<Bytes>(&json!([0, 255])).unwrap().0, [0, 255]);
    assert_eq!(from_value::<Bytes>(&json!("ab")).unwrap().0, b"ab");
}

#[test]
fn null_is_none_and_unit() {
    assert_eq!(read::<Vec<Option<u8>>>("[1,null]"), [Some(1), None]);
    assert_eq!(read::<((), Option<Option<u8>>)>("[null,null]"), ((), None));
    refused::<()>("0");
    refused::<u8>("null");
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Unit;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Meters(f64);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Pair(i8, String);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Point {
    x: i32,
    y: Option<i32>,
}

#[test]
fn structs_come_from_the_kinds_that_they_are_written_as() {
    assert_eq!(read::<Unit>("null"), Unit);
    assert_eq!(read::<Meters>("1.5"), Meters(1.5));
    assert_eq!(read::<Pair>(r#"[-1,"a"]"#), Pair(-1, "a".into()));
    assert_eq!(read::<Point>(r#"{"y":2,"z":[],"x":1}"#), Point { x: 1, y: Some(2) });
    assert_eq!(read::<Point>(r#"{"x":1}"#), Point { x: 1, y: None });
    // serde lets a struct come from a sequence of its fields too.
    assert_eq!(read::<Point>("[1,2]"), Point { x: 1, y: Some(2) });
    refused::<Point>(r#"{"y":1}"#);
    refused::<Point>(r#"{"x":1,"x":1}"#);
}

#[test]
fn an_array_has_as_many_items_as_the_type() {
    assert_eq!(read::<[u8; 2]>("[1,2]"), [1, 2]);
    assert_eq!(read::<Vec<u8>>("[]").len(), 0);
    for text in ["[1]", "[1,2,3]", "[]", r#"{"0":1,"1":2}"#] {
        refused::<[u8; 2]>(text);
        refused::<(u8, u8)>(text);
    }
}

#[test]
fn a_type_that_leaves_members_behind_is_an_error() {
    #[derive(Debug, PartialEq)]
    struct First(String);

    impl<'de> Deserialize<'de> for First {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<First, D::Error> {
            struct FirstVisitor;

            impl<'de> Visitor<'de> for FirstVisitor {
                type Value = First;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("a map with one key")
                }

                fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<First, A::Error> {
                    let (key, _): (String, IgnoredAny) = members.next_entry()?.unwrap();
                    Ok(First(key))
                }
            }

            deserializer.deserialize_map(FirstVisitor)
        }
    }

    assert_eq!(read::<First>(r#"{"a":[1]}"#), First("a".into()));
    refused::<First>(r#"{"a":1,"b":2}"#);
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Shape {
    Empty,
    Circle(u32),
    Line(u32, u32),
    Rectangle { width: u32, height: u32 },
}

#[test]
fn a_variant_is_a_string_or_an_object_with_one_member() {
    assert_eq!(read::<Shape>(r#""Empty""#), Shape::Empty);
    assert_eq!(read::<Shape>(r#"{"Empty":null}"#), Shape::Empty);
    assert_eq!(read::<Shape>(r#"{"Circle":2}"#), Shape::Circle(2));
    assert_eq!(read::<Shape>(r#"{"Line":[1,2]}"#), Shape::Line(1, 2));
    assert_eq!(
        read::<Shape>(r#"{"Rectangle":{"height":4,"width":3}}"#),
        Shape::Rectangle { width: 3, height: 4 }
    );
    for text in [
        "{}",
        r#"{"Circle":1,"Line":[1,2]}"#,
        r#"{"Circle":1,"Circle":1}"#,
        r#""Circle""#,
        r#""Line""#,
        r#""Rectangle""#,
        r#"{"Empty":1}"#,
        r#"{"Line":1}"#,
        r#"{"Line":[1]}"#,
        r#"{"Line":[1,2,3]}"#,
        r#"{"Rectangle":1}"#,
        r#""Square""#,
        r#"{"Square":1}"#,
        "0",
        "null",
        "[]",
    ] {
        refused::<Shape>(text);
    }
}

/// A type makes room by this number, so it has to be right at every step. A text is read as it goes, and nobody knows how
/// many parts there will be.
#[test]
fn a_type_is_told_how_many_parts_a_document_has_left() {
    #[derive(Debug, PartialEq)]
    struct Hints(Vec<Option<usize>>);

    impl<'de> Deserialize<'de> for Hints {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Hints, D::Error> {
            deserializer.deserialize_any(Hints(Vec::new()))
        }
    }

    impl<'de> Visitor<'de> for Hints {
        type Value = Hints;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an array or an object")
        }

        fn visit_seq<A: SeqAccess<'de>>(mut self, mut items: A) -> Result<Hints, A::Error> {
            self.0.push(items.size_hint());
            while items.next_element::<IgnoredAny>()?.is_some() {
                self.0.push(items.size_hint());
            }
            Ok(self)
        }

        fn visit_map<A: MapAccess<'de>>(mut self, mut members: A) -> Result<Hints, A::Error> {
            self.0.push(members.size_hint());
            while members.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                self.0.push(members.size_hint());
            }
            Ok(self)
        }
    }

    for (text, count) in [("[]", 0), ("[1,[2,3],null]", 3), ("{}", 0), (r#"{"a":1,"b":{"c":2},"a":3}"#, 3)] {
        let left: Vec<_> = (0..=count).rev().map(Some).collect();
        let doc = Document::parse(text).unwrap();
        assert_eq!(from_value::<Hints>(&doc).unwrap().0, left, "{text}");
        assert_eq!(from_value::<Hints>(&Value::from(&doc)).unwrap().0, left, "{text}");
        assert_eq!(from_str::<Hints>(text).unwrap().0, vec![None; count + 1], "{text}");
    }
}

/// A type can take a string that names one of its fields. serde would take the number of the field too, which is no part of
/// the data.
#[test]
fn the_name_of_a_field_is_a_string() {
    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(field_identifier, rename_all = "lowercase")]
    enum Field {
        Name,
        Size,
    }

    assert_eq!(read::<[Field; 2]>(r#"["size","\u006eame"]"#), [Field::Size, Field::Name]);
    for text in ["0", "1", "null", "[\"name\"]", r#"{"name":0}"#, r#""Name""#] {
        refused::<Field>(text);
    }
}

#[test]
fn every_type_comes_back_from_what_it_is_written_as() {
    fn assert_comes_back<T: Serialize + for<'de> Deserialize<'de> + PartialEq + fmt::Debug>(value: &T) {
        assert_eq!(&read::<T>(&jstrict::to_string(value).unwrap()), value);
    }

    assert_comes_back(&(Unit, Meters(0.1), Pair(1, "\u{0}".into()), Point { x: 1, y: None }));
    assert_comes_back(&[Shape::Empty, Shape::Circle(1), Shape::Line(1, 2), Shape::Rectangle { width: 1, height: 2 }]);
    assert_comes_back(&BTreeMap::from([(7_u64, 'a'), (u64::MAX, 'b')]));
    assert_comes_back(&BTreeMap::from([(i128::MIN, 1.5_f32), (-1, 0.1)]));
    assert_comes_back(&BTreeMap::from([(true, 1), (false, 2)]));
    assert_comes_back(&BTreeMap::from([(Shape::Empty, 1)]));
    assert_comes_back(&HashMap::from([('c', Some(1)), ('d', None)]));
    assert_comes_back(&json!({"a": [1.50, null, {"a": "b"}], "b": -0}));
}

#[test]
fn a_key_is_read_as_a_number_only_if_its_text_is_that_of_the_integer() {
    assert_eq!(read::<BTreeMap<u8, u8>>(r#"{"1":2}"#), BTreeMap::from([(1, 2)]));
    assert_eq!(read::<BTreeMap<Option<i8>, u8>>(r#"{"-1":2}"#), BTreeMap::from([(Some(-1), 2)]));
    for key in ["01", "+1", "1.0", "1e0", " 1", "1 ", "-0", "", "a", "256", "1.5"] {
        refused::<BTreeMap<u8, u8>>(&format!(r#"{{"{key}":2}}"#));
    }
    refused::<BTreeMap<bool, u8>>(r#"{"True":1}"#);
    refused::<BTreeMap<Shape, u8>>(r#"{"Square":1}"#);
    // The number of a value is not a key, and a key is not a number.
    assert_eq!(read::<BTreeMap<String, u8>>(r#"{"1":2}"#), BTreeMap::from([("1".into(), 2)]));
}

#[test]
fn a_key_can_be_a_number_with_its_text() {
    let map: HashMap<NumberBuf, u8> = read(r#"{"1.50":1,"-7":2}"#);
    assert_eq!((map.len(), map.get(&"1.5".parse::<NumberBuf>().unwrap())), (2, Some(&1)));
    let one = HashMap::from([("1.50".parse::<NumberBuf>().unwrap(), 1)]);
    assert_eq!(to_value(&one).unwrap().to_string(), r#"{"1.50":1}"#);
    for key in ["", "a", "01", "1 ", "NaN"] {
        refused::<HashMap<NumberBuf, u8>>(&format!(r#"{{"{key}":1}}"#));
    }
    // A key is a string for a type that takes both.
    assert!(read::<HashMap<Value, u8>>(r#"{"1":1}"#).contains_key(&json!("1")));
    assert!(read::<HashMap<Str, u8>>(r#"{"1":1}"#).contains_key("1"));
}

#[test]
fn a_key_of_a_float_type_is_the_nearest_number() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(transparent)]
    struct Key<T>(T);

    impl<T> Eq for Key<T> where T: PartialEq {}

    impl Ord for Key<f64> {
        fn cmp(&self, other: &Key<f64>) -> Ordering {
            self.0.total_cmp(&other.0)
        }
    }

    impl PartialOrd for Key<f64> {
        fn partial_cmp(&self, other: &Key<f64>) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    assert_eq!(
        read::<BTreeMap<Key<f64>, u8>>(r#"{"0.5":1,"1e3":2}"#),
        BTreeMap::from([(Key(0.5), 1), (Key(1000.0), 2)])
    );
    refused::<BTreeMap<Key<f64>, u8>>(r#"{"1e999":1}"#);
    refused::<BTreeMap<Key<f64>, u8>>(r#"{"x":1}"#);
}

#[test]
fn the_last_of_two_members_wins_in_a_map_and_a_value_keeps_both() {
    assert_eq!(read::<BTreeMap<String, u8>>(r#"{"a":1,"a":2}"#), BTreeMap::from([("a".into(), 2)]));
    assert_eq!(from_value::<Value>(&parse(r#"{"a":1,"a":2}"#)).unwrap().to_string(), r#"{"a":1,"a":2}"#);
}

#[test]
fn each_type_of_the_crate_takes_its_own_kind_only() {
    let texts = [
        ("null", Kind::Null),
        ("true", Kind::Bool),
        ("1.50", Kind::Number),
        (r#""a""#, Kind::String),
        ("[1.50]", Kind::Array),
        (r#"{"a":1.50}"#, Kind::Object),
    ];
    for (text, kind) in texts {
        let value = parse(text);
        assert_eq!(from_value::<Value>(&value).unwrap().to_string(), text);
        let number = from_value::<NumberBuf>(&value).map(|number| number.to_string());
        let string = from_value::<Str>(&value).map(|string| to_value(&string).unwrap().to_string());
        let array = from_value::<Array>(&value).map(|array| array.to_string());
        let object = from_value::<Object>(&value).map(|object| object.to_string());
        for (result, own) in [(number, Kind::Number), (string, Kind::String), (array, Kind::Array), (object, Kind::Object)] {
            assert_eq!(result.as_deref().ok(), (kind == own).then_some(text), "{text} as {own}");
        }
    }
}
