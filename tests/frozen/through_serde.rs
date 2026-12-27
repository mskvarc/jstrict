//! What serde carries between JSON, the types of a program and other formats.

use jstrict::{
    Array,
    Document,
    Error,
    ErrorKind,
    NumberBuf,
    Object,
    ParseError,
    ParseErrorKind,
    Str,
    Value,
    ValueRef,
    append_to_vec,
    from_slice,
    from_str,
    from_value,
    json,
    to_string,
    to_value,
    to_vec,
};
use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
    de::{self, DeserializeOwned, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use std::{
    collections::BTreeMap,
    f64::consts::E,
    fmt::{self, Debug},
    net::IpAddr,
    thread,
};

/// A decimal with more digits than an `f64` can tell apart.
const LONG: &str = "2.71828182845904523536028747135266249";

/// Checks that `value` is written as `text` and read from it, in every way.
fn there_and_back<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, text: &str) {
    assert_eq!(to_string(value).unwrap(), text);
    let json = to_value(value).unwrap();
    assert_eq!(json.to_string(), text);
    let document = Document::parse(text).unwrap();
    for read in [from_str(text), from_slice(text.as_bytes()), from_value(&document), from_value(&json)] {
        assert_eq!(read.as_ref(), Ok(value), "{text}");
    }
}

/// `levels` arrays inside of each other.
fn arrays(levels: usize) -> String {
    ["[".repeat(levels), "]".repeat(levels)].concat()
}

/// An enum with each kind of variant.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
enum Shape {
    Unit,
    Newtype(u8),
    Tuple(u8, bool),
    Struct { side: u8 },
}

#[test]
fn each_type_has_its_json() {
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Fields {
        b: u8,
        a: Option<String>,
        c: Option<u8>,
    }
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Newtype(Vec<u8>);
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Pair(u8, String);
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Unit;

    let fields = Fields {
        b: 1,
        a: Some("x".to_owned()),
        c: None,
    };
    there_and_back(&fields, r#"{"b":1,"a":"x","c":null}"#);
    there_and_back(&BTreeMap::from([("a".to_owned(), true), ("b".to_owned(), false)]), r#"{"a":true,"b":false}"#);
    there_and_back(&vec![-1, 2], "[-1,2]");
    there_and_back(&(1, "a".to_owned(), 'b'), r#"[1,"a","b"]"#);
    there_and_back(&Newtype(vec![1, 2]), "[1,2]");
    there_and_back(&Pair(1, "a".to_owned()), r#"[1,"a"]"#);
    there_and_back(&((), Unit), "[null,null]");
    let shapes = vec![Shape::Unit, Shape::Newtype(1), Shape::Tuple(2, true), Shape::Struct { side: 3 }];
    there_and_back(&shapes, r#"["Unit",{"Newtype":1},{"Tuple":[2,true]},{"Struct":{"side":3}}]"#);
    there_and_back(&vec![Some(Some(1)), None], "[1,null]");
    assert_eq!(to_string(&Some(None::<u8>)).unwrap(), "null");
    assert_eq!(from_str::<Option<Option<u8>>>("null"), Ok(None));
}

#[test]
fn a_key_is_the_text_of_what_the_type_has() {
    #[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug)]
    enum Side {
        Left,
        Right,
    }
    #[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug)]
    struct Newtype<T>(T);

    there_and_back(&BTreeMap::from([(-1_i8, 0), (20, 1)]), r#"{"-1":0,"20":1}"#);
    there_and_back(&BTreeMap::from([(u128::MAX, 0)]), r#"{"340282366920938463463374607431768211455":0}"#);
    there_and_back(&BTreeMap::from([(false, 0), (true, 1)]), r#"{"false":0,"true":1}"#);
    there_and_back(&BTreeMap::from([('a', 0), ('\u{e9}', 1)]), "{\"a\":0,\"\u{e9}\":1}");
    there_and_back(&BTreeMap::from([(Side::Left, 0), (Side::Right, 1)]), r#"{"Left":0,"Right":1}"#);
    there_and_back(&BTreeMap::from([(Newtype(7), 0)]), r#"{"7":0}"#);
    there_and_back(&BTreeMap::from([(Newtype(true), 0)]), r#"{"true":0}"#);
    there_and_back(&BTreeMap::from([(Newtype('a'), 0)]), r#"{"a":0}"#);
    there_and_back(&BTreeMap::from([(Newtype(Side::Left), 0)]), r#"{"Left":0}"#);
    there_and_back(&BTreeMap::from([(Newtype("a b".to_owned()), 0)]), r#"{"a b":0}"#);
}

#[test]
fn bytes_become_numbers() {
    #[derive(PartialEq, Debug)]
    struct Bytes(Vec<u8>);

    impl Serialize for Bytes {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_bytes(&self.0)
        }
    }

    impl<'de> Deserialize<'de> for Bytes {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Bytes, D::Error> {
            struct Items;

            impl<'de> Visitor<'de> for Items {
                type Value = Bytes;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("bytes")
                }

                fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Bytes, A::Error> {
                    let mut bytes = Vec::new();
                    while let Some(byte) = items.next_element()? {
                        bytes.push(byte);
                    }
                    Ok(Bytes(bytes))
                }
            }

            deserializer.deserialize_bytes(Items)
        }
    }

    there_and_back(&Bytes(b"\0a\xff".to_vec()), "[0,97,255]");
}

#[test]
fn a_key_that_a_type_writes_twice_is_there_twice() {
    struct Twice;

    impl Serialize for Twice {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_map([("a", 1), ("b", 2), ("a", 3)])
        }
    }

    assert_eq!(to_string(&Twice).unwrap(), r#"{"a":1,"b":2,"a":3}"#);
    assert_eq!(to_value(&Twice).unwrap().to_string(), r#"{"a":1,"b":2,"a":3}"#);
}

#[test]
fn a_type_gets_every_member() {
    #[derive(Debug)]
    struct Members(Vec<(String, u8)>);

    impl<'de> Deserialize<'de> for Members {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Members, D::Error> {
            struct All;

            impl<'de> Visitor<'de> for All {
                type Value = Members;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("an object")
                }

                fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Members, A::Error> {
                    let mut all = Vec::new();
                    while let Some(member) = members.next_entry()? {
                        all.push(member);
                    }
                    Ok(Members(all))
                }
            }

            deserializer.deserialize_map(All)
        }
    }
    #[derive(Deserialize, PartialEq, Debug)]
    struct Fields {
        a: u8,
        b: u8,
    }

    let text = r#"{"b":1,"a":2,"b":3}"#;
    let members: Members = from_str(text).unwrap();
    assert_eq!(members.0, [("b".to_owned(), 1), ("a".to_owned(), 2), ("b".to_owned(), 3)]);
    assert_eq!(from_str::<Fields>(text).unwrap_err().kind(), ErrorKind::Serde);
    assert_eq!(from_str::<Fields>(r#"{"b":1,"a":2}"#), Ok(Fields { a: 2, b: 1 }));
    assert_eq!(from_str(text), Ok(BTreeMap::from([("a".to_owned(), 2), ("b".to_owned(), 3)])));
}

#[test]
fn json_is_human_readable() {
    let address = IpAddr::from([127, 0, 0, 1]);
    there_and_back(&address, r#""127.0.0.1""#);
    there_and_back(&BTreeMap::from([(address, vec![address])]), r#"{"127.0.0.1":["127.0.0.1"]}"#);
}

#[test]
fn a_fault_in_an_ignored_part_is_an_error() {
    #[derive(Deserialize, PartialEq, Debug)]
    struct Port {
        port: u16,
    }

    assert_eq!(from_str(r#"{"port":80,"other":[1]}"#), Ok(Port { port: 80 }));
    for text in [
        r#"{"port":80} x"#,
        r#"{"port":80,"other":01}"#,
        r#"{"port":80,"other":"\ud800"}"#,
        r#"{"port":80,"other":"\x"}"#,
        "{\"port\":80,\"other\":\"\t\"}",
        r#"{"port":80,"other":[1,]}"#,
        r#"{"port":80,"\ud800":1}"#,
        r#"{"port":80"#,
        "\u{feff}{\"port\":80}",
    ] {
        let expected = Value::parse(text).unwrap_err();
        for error in [from_str::<Port>(text).unwrap_err(), from_slice::<Port>(text.as_bytes()).unwrap_err()] {
            assert_eq!(error.parse_error(), Some(&expected), "{text}");
        }
        assert!(from_str::<IgnoredAny>(text).is_err(), "{text}");
    }
    assert!(from_slice::<Port>(b"{\"port\":80,\"other\":\"\xff\"}").is_err());
}

#[test]
fn a_float_that_is_no_number_is_an_error() {
    for float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(to_value(&[float]).unwrap_err().kind(), ErrorKind::NonFinite);
        assert_eq!(to_string(&Some(float)).unwrap_err().kind(), ErrorKind::NonFinite);
    }
    assert_eq!(to_value(&f32::NAN).unwrap_err().kind(), ErrorKind::NonFinite);
}

#[test]
fn a_type_of_the_crate_keeps_everything() {
    #[derive(Serialize, Deserialize)]
    struct Holder {
        value: Value,
        number: NumberBuf,
        array: Array,
        object: Object,
        text: Str,
    }

    let value = format!(r#"{{"b":[{LONG},1.50,-0,1E+400],"a":null,"b":"\u0000"}}"#);
    for text in [value.as_str(), LONG, "1.0", "[1e2]", "null", "\"a\""] {
        let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
        assert_eq!([to_string(&value).unwrap(), to_string(&document).unwrap()], [text; 2]);
        assert_eq!([to_value(&value).unwrap().to_string(), to_value(&document).unwrap().to_string()], [text; 2]);
        assert_eq!(from_str::<Value>(text).unwrap().to_string(), text);
        let read = [from_value::<Value>(&value).unwrap(), from_value::<Value>(&document).unwrap()];
        assert_eq!(read.map(|value| value.to_string()), [text; 2]);
    }
    let text = format!(r#"{{"value":{value},"number":{LONG},"array":[1.50,{LONG}],"object":{value},"text":"é"}}"#);
    let holder: Holder = from_str(&text).unwrap();
    assert_eq!(holder.number.as_str(), LONG);
    assert_eq!([to_string(&holder).unwrap(), to_value(&holder).unwrap().to_string()], [&*text; 2]);
}

#[test]
fn a_text_is_borrowed_from_the_json() {
    #[derive(Deserialize)]
    struct Names<'a> {
        plain: &'a str,
        escaped: &'a str,
    }

    let text = r#"{"plain":"ab","escaped":"a\u0062\n"}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    for json in [ValueRef::from(&value), document.root()] {
        let names: Names<'_> = from_value(json).unwrap();
        assert_eq!((names.plain, names.escaped), ("ab", "ab\n"));
    }
}

#[test]
fn a_type_of_number_gets_the_number_that_it_asks_for() {
    assert_eq!(from_str::<[u8; 4]>("[7,1.0,1e2,-0]"), Ok([7, 1, 100, 0]));
    assert_eq!(from_str::<i128>("-170141183460469231731687303715884105728"), Ok(i128::MIN));
    assert_eq!(
        from_str::<[f64; 4]>("[0.1,0.10000000000000000001,1152921504606846976,3]"),
        Ok([0.1, 0.1, 1_152_921_504_606_846_976.0, 3.0])
    );
    // Above the middle of 1 and the next `f32` by less than an `f64` can tell.
    assert_eq!(from_str::<f32>("1.00000005960464477539062500000001"), Ok(1.0 + f32::EPSILON));
    for error in [
        from_str::<u8>("256").err(),
        from_str::<u8>("-1").err(),
        from_str::<u8>("1.5").err(),
        from_str::<u128>("1e39").err(),
        from_str::<f64>("1e400").err(),
        from_str::<f32>("1e39").err(),
    ] {
        assert_eq!(error.map(|error| error.kind()), Some(ErrorKind::Serde));
    }
}

/// The number that a type gets which takes anything.
#[derive(PartialEq, Debug)]
enum Shown {
    /// An integer above zero, or zero.
    Positive(u128),
    /// An integer below zero.
    Negative(i128),
    /// The bits of a float.
    Float(u64),
}

impl<'de> Deserialize<'de> for Shown {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Shown, D::Error> {
        struct AnyNumber;

        impl Visitor<'_> for AnyNumber {
            type Value = Shown;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number")
            }

            fn visit_u64<E: de::Error>(self, integer: u64) -> Result<Shown, E> {
                Ok(Shown::Positive(integer.into()))
            }

            fn visit_u128<E: de::Error>(self, integer: u128) -> Result<Shown, E> {
                Ok(Shown::Positive(integer))
            }

            fn visit_i64<E: de::Error>(self, integer: i64) -> Result<Shown, E> {
                Ok(Shown::Negative(integer.into()))
            }

            fn visit_i128<E: de::Error>(self, integer: i128) -> Result<Shown, E> {
                Ok(Shown::Negative(integer))
            }

            fn visit_f64<E: de::Error>(self, float: f64) -> Result<Shown, E> {
                Ok(Shown::Float(float.to_bits()))
            }
        }

        deserializer.deserialize_any(AnyNumber)
    }
}

/// The CBOR of a value, or `None` if there is an error.
fn cbor(value: impl Serialize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    ciborium::into_writer(&value, &mut bytes).ok().map(|()| bytes)
}

#[test]
fn anybody_else_gets_a_number_that_stands_for_the_same() {
    let written = |text: &str| cbor(Value::parse(text).unwrap());
    for (text, integer) in [
        ("0", 0),
        ("7", 7),
        ("18446744073709551616", 1 << 64),
        ("340282366920938463463374607431768211455", u128::MAX),
    ] {
        assert_eq!(from_str(text), Ok(Shown::Positive(integer)));
        assert_eq!(written(text), cbor(integer));
    }
    for (text, integer) in [("-7", -7), ("-9223372036854775809", -(1 << 63) - 1)] {
        assert_eq!(from_str(text), Ok(Shown::Negative(integer)));
        assert_eq!(written(text), cbor(integer));
    }
    for (text, float) in [("2.50", 2.5_f64), ("1.0", 1.0), ("1e2", 100.0), ("-0", -0.0), ("1e300", 1e300)] {
        assert_eq!(from_str(text), Ok(Shown::Float(float.to_bits())));
        assert_eq!(written(text), cbor(float));
    }
    for (text, rounded) in [(LONG, E), ("1.00000000000000000001", 1.0), ("1e-400", 0.0), ("1e400", f64::INFINITY)] {
        assert_ne!(written(text), cbor(rounded));
    }
}

#[test]
fn a_buffer_of_serde_keeps_the_value_of_a_number() {
    #[derive(Deserialize)]
    struct Numbers {
        number: NumberBuf,
        value: Value,
        integer: u8,
        float: f64,
    }
    #[derive(Deserialize)]
    struct Flat {
        #[serde(flatten)]
        numbers: Numbers,
        #[serde(flatten)]
        rest: Object,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Untagged {
        Numbers(Numbers),
    }
    #[derive(Deserialize)]
    #[serde(tag = "type")]
    enum Tagged {
        Numbers(Numbers),
    }

    for number in ["7", "1.50", "-0", "-1e2", "18446744073709551615", "-9223372036854775808", "1e300"] {
        let more = format!(r#"[{number},{{"a":{number}}}]"#);
        let text = format!(r#"{{"type":"Numbers","number":{number},"value":{more},"integer":200,"float":2.50,"more":{more}}}"#);
        let flat: Flat = from_str(&text).unwrap();
        assert_eq!(flat.rest.get_last("more"), Some(&Value::parse(&more).unwrap()), "{number}");
        let Untagged::Numbers(untagged) = from_str(&text).unwrap();
        let Tagged::Numbers(tagged) = from_str(&text).unwrap();
        for numbers in [flat.numbers, untagged, tagged] {
            assert_eq!(numbers.number, number.parse::<NumberBuf>().unwrap());
            assert_eq!(numbers.value, Value::parse(&more).unwrap());
            assert_eq!((numbers.integer, numbers.float.to_bits()), (200, 2.5_f64.to_bits()));
        }
    }
}

#[test]
fn another_format_gets_what_a_type_stands_for() {
    /// Checks that `json` has the bytes of `plain`, and that it comes back from them.
    fn check<T: Serialize + DeserializeOwned + PartialEq + Debug>(json: &T, plain: impl Serialize) {
        let bytes = rmp_serde::to_vec_named(&plain).unwrap();
        assert_eq!(rmp_serde::to_vec_named(json).unwrap(), bytes);
        assert_eq!(&rmp_serde::from_slice::<T>(&bytes).unwrap(), json);
        assert_eq!(cbor(json), cbor(&plain));
        assert_eq!(&ciborium::from_reader::<T, _>(&*cbor(&plain).unwrap()).unwrap(), json);
    }

    #[derive(Serialize)]
    struct Plain {
        b: (u8, f64, bool),
        a: Option<&'static str>,
    }

    let plain = || Plain { b: (1, 2.5, true), a: None };
    let value = json!({"b": [1, 2.5, true], "a": null});
    check(&Value::Null, ());
    check(&json!("a"), "a");
    check(&Str::from("a"), "a");
    check(&NumberBuf::from(-7), -7);
    check(&"2.5".parse::<NumberBuf>().unwrap(), 2.5);
    check(&Array::from([1, 2]), [1, 2]);
    check(&value, plain());
    check(&Object::try_from(value.clone()).unwrap(), plain());
    let document = Document::parse(value.to_string()).unwrap();
    assert_eq!(rmp_serde::to_vec_named(&document).unwrap(), rmp_serde::to_vec_named(&plain()).unwrap());
    let twice = Value::parse(r#"{"b":1,"a":2,"b":3}"#).unwrap();
    let back: Value = rmp_serde::from_slice(&rmp_serde::to_vec(&twice).unwrap()).unwrap();
    assert!(back.is_identical(&twice));
}

/// Arrays inside of each other.
#[derive(Serialize, Deserialize)]
struct Nested(Vec<Nested>);

impl Nested {
    /// So many arrays.
    fn of(levels: usize) -> Nested {
        (1..levels).fold(Nested(Vec::new()), |inner, _| Nested(vec![inner]))
    }
}

#[test]
fn serde_goes_through_128_levels_and_stops_before_the_stack_ends() {
    let work = || {
        assert_eq!(to_string(&Nested::of(128)).unwrap(), arrays(128));
        assert!(from_str::<Nested>(&arrays(128)).is_ok());
        let value = Value::parse(arrays(128)).unwrap();
        let bytes = rmp_serde::to_vec(&value).unwrap();
        assert_eq!(rmp_serde::from_slice::<Value>(&bytes).unwrap(), value);
        assert!(from_str::<Nested>(&arrays(100_000)).is_err());
        assert!(rmp_serde::to_vec(&Value::parse(arrays(100_000)).unwrap()).is_err());
        // In MessagePack 0x91 starts an array with one item.
        assert!(rmp_serde::from_slice::<Value>(&[&*vec![0x91; 100_000], &*bytes].concat()).is_err());
    };
    thread::Builder::new().stack_size(2 << 20).spawn(work).unwrap().join().unwrap();
}

#[test]
fn a_value_has_any_depth_on_its_way_to_another_one() {
    #[derive(Serialize, Deserialize)]
    struct Holder {
        json: Value,
    }

    let text = format!(r#"{{"json":{}}}"#, arrays(100_000));
    let holder: Holder = from_str(&text).unwrap();
    assert_eq!(to_string(&holder).unwrap(), text);
    let held = to_value(&holder).unwrap();
    assert_eq!(from_value::<Holder>(&held).unwrap().json.to_string(), arrays(100_000));
    assert_eq!(to_value(&held).unwrap().to_string(), text);
    assert_eq!(from_value::<Value>(&held).unwrap().to_string(), text);
}

/// A type with a type inside.
#[derive(Deserialize, PartialEq, Debug)]
struct Server {
    port: u16,
    limits: Option<BTreeMap<u8, bool>>,
    shape: Option<Shape>,
}

#[test]
fn an_error_has_the_place_of_what_does_not_fit() {
    let error = from_str::<Vec<Server>>("[\n{\"port\": }]").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Parse);
    assert_eq!(error.parse_error().map(ParseError::kind), Some(ParseErrorKind::UnexpectedCharacter));
    for (text, place) in [
        ("[\n {\"port\": \"80\"}]", (2, 11)),
        ("[\n {\"port\": 70000}]", (2, 11)),
        ("[\n {\"limits\": null}]", (2, 2)),
        ("[\n {\"port\": 80, \"limits\": {\"1\": true, \"x\": true}}]", (2, 37)),
        ("[\n {\"port\": 80, \"limits\": {\"1\": 1}}]", (2, 31)),
        ("[\n {\"port\": 80, \"shape\": \"Unit\"},\n {\"port\": 80, \"shape\": \"Circle\"}]", (3, 24)),
        ("{\n\"port\": 80}", (1, 1)),
    ] {
        let document = Document::parse(text).unwrap();
        for error in [
            from_str::<Vec<Server>>(text).unwrap_err(),
            from_slice::<Vec<Server>>(text.as_bytes()).unwrap_err(),
            from_value::<Vec<Server>>(&document).unwrap_err(),
        ] {
            assert_eq!((error.kind(), error.parse_error()), (ErrorKind::Serde, None));
            assert_eq!(error.location().map(|at| (at.line(), at.column())), Some(place), "{text}");
        }
        let error = from_value::<Vec<Server>>(&Value::parse(text).unwrap()).unwrap_err();
        assert_eq!((error.kind(), error.location()), (ErrorKind::Serde, None));
    }
}

#[test]
fn no_message_shows_a_string_that_does_not_fit() {
    /// Checks the messages of the error for a type that wants something else than this string.
    fn check<T: DeserializeOwned + Debug>(text: &str) {
        let error: Error = from_str::<T>(text).unwrap_err();
        for message in [format!("{error}"), format!("{error:#}"), format!("{error:?}")] {
            assert!(!message.contains("hunter2"), "{message}");
        }
    }

    check::<u8>("\"hunter2\"");
    check::<f64>("\"hunter2\"");
    check::<bool>("\"hunter2\"");
    check::<char>("\"hunter2\"");
    check::<()>("\"hunter2\"");
    check::<Vec<u8>>("\"hunter2\"");
    check::<BTreeMap<String, u8>>("\"hunter2\"");
    check::<Server>(r#"{"port":"hunter2"}"#);
    check::<Shape>(r#"{"Newtype":"hunter2"}"#);
    check::<NumberBuf>("\"hunter2\"");
    check::<Array>("\"hunter2\"");
    check::<Object>("\"hunter2\"");
}

/// Checks that a type has the text of the value that it turns into, or fails as that does.
fn assert_text_of_its_value<T: ?Sized + Serialize>(value: &T) {
    let expected = to_value(value).map(|value| value.to_string());
    match (to_string(value), expected) {
        (Ok(text), Ok(expected)) => assert_eq!(text, expected),
        (Err(error), Err(expected)) => assert_eq!((error.kind(), error.location()), (expected.kind(), None)),
        (text, expected) => panic!("{text:?} and {expected:?}"),
    }
}

#[test]
fn a_type_has_the_text_of_its_value() {
    let shapes = [Shape::Unit, Shape::Newtype(1), Shape::Tuple(2, true), Shape::Struct { side: 3 }];
    assert_text_of_its_value(&(shapes, 'é', "\"\\/\u{8}\u{c}\n\r\t\u{0}\u{1f}\u{7f}\u{1f600}", ()));
    assert_text_of_its_value(&[1.0, 1.5, -0.0, 1e15, 1e16, 1e21, 1e-6, 1e-7, 1e300, E]);
    assert_text_of_its_value(&[1.0_f32, 0.1, 1e21, f32::MAX]);
    assert_text_of_its_value(&(u128::MAX, i128::MIN, u64::MAX, i64::MIN, 0_u8));
    assert_text_of_its_value(&BTreeMap::from([(1, Some("a")), (2, None)]));
    assert_text_of_its_value(&BTreeMap::from([(true, vec![0; 0]), (false, vec![1, 2])]));
    let text = format!(r#"{{"b":[1.50,{LONG}],"a":"\n","b":{}}}"#, arrays(1_000));
    let json = Value::parse(&text).unwrap();
    assert_text_of_its_value(&(&json, Document::parse(&text).unwrap(), json.as_object()));

    assert_text_of_its_value(&f64::NAN);
    assert_text_of_its_value(&[Some(f32::INFINITY)]);
    assert_text_of_its_value(&BTreeMap::from([((), 1)]));
    assert_text_of_its_value(&BTreeMap::from([(vec![1], 1)]));
    assert!(to_string(&f64::NAN).is_err() && to_string(&BTreeMap::from([((), 1)])).is_err());
}

#[test]
fn a_type_has_one_text_wherever_it_goes() {
    let value = (vec![0.5; 20_000], "a\n", Shape::Struct { side: 3 });
    let text = to_string(&value).unwrap().into_bytes();
    assert!(to_vec(&value).unwrap() == text);
    #[cfg(feature = "std")]
    {
        let mut out = Vec::new();
        jstrict::to_writer(&mut out, &value).unwrap();
        assert!(out == text);
    }
    for before in [b"".as_slice(), b"[", b"not JSON \xff"] {
        for room in [0, 1, 1_000_000] {
            let mut out = Vec::with_capacity(before.len() + room);
            out.extend_from_slice(before);
            append_to_vec(&mut out, &value).unwrap();
            assert!(out == [before, &text].concat());
            out.truncate(before.len());
            append_to_vec(&mut out, &(&value, f64::NAN)).unwrap_err();
            assert_eq!(out, before);
        }
    }
}

#[cfg(feature = "std")]
#[test]
fn an_output_and_a_type_fail_each_in_its_own_way() {
    use std::io;

    /// An output that takes some bytes and then has no room.
    struct Full(usize);

    impl io::Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let taken = bytes.len().min(self.0);
            self.0 -= taken;
            if taken == 0 { Err(io::Error::other("full")) } else { Ok(taken) }
        }

        fn flush(&mut self) -> io::Result<()> {
            panic!("nobody asked for this")
        }
    }

    for room in [0, 3, 70_000] {
        let error = jstrict::to_writer(Full(room), &vec![7; 100_000]).unwrap_err();
        assert_eq!((error.kind(), error.to_string().as_str()), (io::ErrorKind::Other, "full"));
    }
    assert!(jstrict::to_writer(Full(5), &[1, 2]).is_ok());
    let error = jstrict::to_writer(Full(100), &[1.0, f64::NAN]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(error.downcast::<Error>().unwrap().kind(), ErrorKind::NonFinite);
}
