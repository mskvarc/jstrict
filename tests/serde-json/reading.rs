//! What both crates read.

use std::{
    collections::BTreeMap,
    fmt::{self, Debug},
};

use jstrict::{Array, Document, Number, Object, ParseErrorKind, Value, from_slice, from_str, from_value};
use serde::{
    Deserialize,
    Deserializer,
    de::{DeserializeOwned, IgnoredAny, Visitor},
};
use serde_json::value::RawValue;

use crate::{has_arbitrary_precision, has_float_roundtrip};

/// A decimal with more digits than an `f64` can tell apart.
const LONG: &str = "3.14159265358979323846264338327950288";

/// The reasons why a type is read in two ways.
const INTEGER_BY_VALUE: &str = "An integer with a fraction or an exponent, or `-0`, for an integer type";
const LAST_BIT: &str = "An `f64` or an `f32` with many digits, such as `122.416294033786585`";
const SINGLE_PAST_ITS_RANGE: &str = "A number past the range of an `f32`";
const NO_EXACT_NUMBER: &str = "A number that is not an exact `f64`, for an `f64` behind a buffer or for `serde_json::Value`";
const DECIMAL_WITH_ITS_TEXT: &str = "A decimal in the same places, with the feature `arbitrary_precision`";
const NOT_UNICODE: &str = "A string with half of a surrogate pair, a control character or bytes that are not UTF-8, which the type ignores or takes as bytes";
const ONE_LEVEL_MORE: &str = "128 levels";

#[derive(Deserialize, Debug, PartialEq)]
struct Unit;

#[derive(Deserialize, Debug, PartialEq)]
struct Newtype(u8);

#[derive(Deserialize, Debug, PartialEq)]
struct Pair(u8, f64);

#[derive(Deserialize, Debug, PartialEq)]
struct Fields {
    a: u8,
    b: Option<String>,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Flat<T> {
    #[serde(flatten)]
    rest: BTreeMap<String, T>,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Integer(u64),
    Float(f64),
    Text(String),
    List(Vec<Untagged>),
    Map(BTreeMap<String, Untagged>),
    Null,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "a")]
enum Tagged {
    B { c: f64 },
}

#[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Variant {
    Empty,
    One(u8),
    Two(u8, u8),
    Named { a: u8 },
}

/// Bytes, for which JSON has a string.
#[derive(Debug, PartialEq)]
struct Bytes(Vec<u8>);

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Bytes, D::Error> {
        struct BytesVisitor;

        impl Visitor<'_> for BytesVisitor {
            type Value = Bytes;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bytes")
            }

            fn visit_bytes<E>(self, bytes: &[u8]) -> Result<Bytes, E> {
                Ok(Bytes(bytes.into()))
            }

            fn visit_str<E>(self, text: &str) -> Result<Bytes, E> {
                Ok(Bytes(text.into()))
            }
        }

        deserializer.deserialize_byte_buf(BytesVisitor)
    }
}

/// The texts that every type reads.
fn texts() -> Vec<String> {
    let parts = [
        "0",
        "-0",
        "-0.0",
        "1",
        "-1",
        "255",
        "256",
        "1.0",
        "1.5",
        "1e2",
        "1E+2",
        "0.1",
        LONG,
        "122.416294033786585",
        "1e39",
        "1e400",
        "-1e400",
        "1e-400",
        "9007199254740993",
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775809",
        "340282366920938463463374607431768211456",
        "null",
        "true",
        r#""""#,
        r#""a""#,
        r#""1""#,
        r#""B""#,
        r#""\ud800""#,
        r#""\u0000""#,
        r#""Empty""#,
        r#""One""#,
        "[]",
        "{}",
    ];
    let around = [
        "@",
        " @\n",
        "[@]",
        "[@,2]",
        "[@,2,3]",
        r#"{"a":@}"#,
        r#"{"b":@,"a":1}"#,
        r#"{"a":"B","c":@}"#,
        r#"{"One":@}"#,
        r#"{"Empty":@}"#,
        r#"{"Two":[@,1]}"#,
        r#"{"Named":{"a":@}}"#,
        r#"{"a":1,"a":@}"#,
        r#"{"a":1,"z":@}"#,
        r#"{"1":@}"#,
    ];
    let keys = ["1", "01", "-1", "-0", "1.0", "1e0", "1.5", " 1", "true", "Empty", "One", "", "256", "1e400"];
    let whole = [
        r#"{"Named":[1]}"#,
        r#"{"Two":[]}"#,
        r#"{"Two":[1]}"#,
        r#"{"Two":[1,2,3]}"#,
        r#"{"Empty":null,"One":1}"#,
        "\u{feff}1",
        "1 2",
        "[1,]",
        "",
        "{\"a\" 1}",
        "[1",
        "nul",
        "\"\t\"",
        "\"\\x\"",
        "01",
        "+1",
        "1.",
        ".5",
    ];
    let mut texts: Vec<String> = parts
        .iter()
        .flat_map(|part| around.iter().map(move |around| around.replace('@', part)))
        .collect();
    texts.extend(keys.map(|key| format!(r#"{{"{key}":1}}"#)));
    texts.extend(whole.map(String::from));
    for levels in [126, 127, 128, 129, 1_000] {
        let array = format!("{}{}", "[".repeat(levels), "]".repeat(levels));
        texts.push(format!(r#"{{"a":1,"z":{array}}}"#));
        texts.push(array);
    }
    texts
}

/// Texts with a byte that is not UTF-8, for each place where a type can meet one.
const NOT_UTF_8: [&[u8]; 4] = [b"\"\xff\"", b"[\"\xff\"]", b"{\"a\":1,\"z\":\"\xff\"}", b"{\"\xff\":1}"];

/// Whether a number for which `is_so` holds is somewhere in `value`.
fn has_number(value: &Value, is_so: fn(&Number) -> bool) -> bool {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => false,
        Value::Number(number) => is_so(number),
        Value::Array(items) => items.iter().any(|item| has_number(item, is_so)),
        Value::Object(object) => object.values().any(|value| has_number(value, is_so)),
    }
}

/// `value` with every integer written in digits alone.
fn with_plain_integers(value: &Value) -> Value {
    match value {
        Value::Number(number) => number.to_i128().map_or_else(|| value.clone(), Value::from),
        Value::Array(items) => items.iter().map(with_plain_integers).collect::<Array>().into(),
        Value::Object(object) => object.iter().map(|(key, value)| (key, with_plain_integers(value))).collect::<Object>().into(),
        Value::Null | Value::Bool(_) | Value::String(_) => value.clone(),
    }
}

/// Whether `number` is not an exact `f64`, or an integer that needs more than 64 bits.
fn is_no_plain_number(number: &Number) -> bool {
    let is_small = number.to_i64().is_some() || number.to_u64().is_some();
    !is_small && (number.to_f64().is_none() || !is_decimal(number))
}

/// Whether `number` is one that `serde_json` with `arbitrary_precision` keeps as a text.
fn is_decimal(number: &Number) -> bool {
    number.as_str().contains(['.', 'e', 'E']) || number.as_str() == "-0"
}

/// How a type asks for its parts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// By the type of each part.
    ByType,
    /// For anything, as a buffer of serde does.
    ForAnything,
}

/// Reads `text` into `T` with both crates, and gives the reason why they differ, if they do.
fn compare<T: DeserializeOwned + Debug + PartialEq>(text: &[u8], asks: Asks) -> Option<&'static str> {
    let (ours, theirs) = match (from_slice::<T>(text), serde_json::from_slice::<T>(text)) {
        (Ok(ours), Ok(theirs)) if ours == theirs => return None,
        (Err(_), Err(_)) => return None,
        differing => differing,
    };
    let shown = String::from_utf8_lossy(text);
    let value = match Value::parse(text) {
        Ok(value) => value,
        Err(error) => {
            let is_control = error.unexpected().is_some_and(char::is_control);
            let is_no_text = is_control || matches!(error.kind(), ParseErrorKind::LoneSurrogate | ParseErrorKind::InvalidUtf8);
            assert!(is_no_text && theirs.is_ok(), "{shown}: {error}");
            return Some(NOT_UNICODE);
        }
    };
    let has = |is_so| has_number(&value, is_so);
    let is_by_value = || {
        let plain = serde_json::from_str::<T>(&with_plain_integers(&value).to_string());
        ours.is_ok() && ours.as_ref().ok() == plain.ok().as_ref()
    };
    let reason = match (asks, &ours, &theirs) {
        (_, Ok(_), Err(_)) if shown.contains(&"[".repeat(127)) => ONE_LEVEL_MORE,
        (Asks::ByType, Ok(_), Err(_)) if is_by_value() => INTEGER_BY_VALUE,
        (Asks::ByType, Err(_), Ok(_)) if !has_float_roundtrip() && has(|number| number.to_f32_rounded().is_none()) => SINGLE_PAST_ITS_RANGE,
        (_, Ok(_), Ok(_)) if !has_float_roundtrip() && has(|number| number.as_str().len() > 15) => LAST_BIT,
        (Asks::ForAnything, Err(_), Ok(_)) if has(is_no_plain_number) => NO_EXACT_NUMBER,
        (Asks::ForAnything, Ok(_), _) if has_arbitrary_precision() && has(is_decimal) => DECIMAL_WITH_ITS_TEXT,
        (_, _, _) => panic!("no reason for {shown}: {ours:?} and {theirs:?}"),
    };
    Some(reason)
}

/// Compares the two crates on `T` with every text, and checks that they differ only for the `reasons`. Adds those
/// that were met to `met`.
fn check<T: DeserializeOwned + Debug + PartialEq>(name: &str, asks: Asks, reasons: &[&str], met: &mut Vec<&str>) {
    let texts = texts();
    for text in texts.iter().map(String::as_bytes).chain(NOT_UTF_8) {
        if let Some(reason) = compare::<T>(text, asks) {
            assert!(
                reasons.contains(&reason),
                "{name} differs on {} because of: {reason}",
                String::from_utf8_lossy(text)
            );
            met.push(reason);
        }
    }
}

#[test]
fn every_type_is_read_in_the_same_way_except_for_a_known_reason() {
    let mut met = Vec::new();
    /// Checks each type with the reasons that a difference can have.
    macro_rules! check {
        ($asks:ident: $($type:ty: [$($reason:ident),*];)*) => {
            $(check::<$type>(stringify!($type), Asks::$asks, &[$($reason),*], &mut met);)*
        };
    }
    check! { ByType:
        bool: [];
        char: [];
        String: [];
        (): [];
        Unit: [];
        f64: [LAST_BIT];
        f32: [LAST_BIT, SINGLE_PAST_ITS_RANGE];
        Vec<f64>: [LAST_BIT];
        Vec<f32>: [LAST_BIT, SINGLE_PAST_ITS_RANGE];
        BTreeMap<String, String>: [];
        BTreeMap<bool, f64>: [];
        u8: [INTEGER_BY_VALUE];
        i64: [INTEGER_BY_VALUE];
        u64: [INTEGER_BY_VALUE];
        i128: [INTEGER_BY_VALUE];
        u128: [INTEGER_BY_VALUE];
        Option<u8>: [INTEGER_BY_VALUE];
        Vec<u8>: [INTEGER_BY_VALUE];
        (u8, u8): [INTEGER_BY_VALUE];
        Newtype: [INTEGER_BY_VALUE];
        Pair: [INTEGER_BY_VALUE];
        Variant: [INTEGER_BY_VALUE];
        Fields: [INTEGER_BY_VALUE, NOT_UNICODE];
        BTreeMap<String, u8>: [INTEGER_BY_VALUE];
        BTreeMap<u8, u8>: [INTEGER_BY_VALUE];
        BTreeMap<i64, u8>: [INTEGER_BY_VALUE];
        BTreeMap<Variant, u8>: [INTEGER_BY_VALUE];
        IgnoredAny: [NOT_UNICODE];
        Bytes: [NOT_UNICODE];
        Vec<Bytes>: [NOT_UNICODE];
    }
    check! { ForAnything:
        Flat<u8>: [];
        Flat<f64>: [LAST_BIT, NO_EXACT_NUMBER, DECIMAL_WITH_ITS_TEXT];
        Flat<f32>: [LAST_BIT, NO_EXACT_NUMBER, DECIMAL_WITH_ITS_TEXT];
        Tagged: [LAST_BIT, NO_EXACT_NUMBER, DECIMAL_WITH_ITS_TEXT];
        Untagged: [LAST_BIT, NO_EXACT_NUMBER, DECIMAL_WITH_ITS_TEXT, ONE_LEVEL_MORE];
        serde_json::Value: [LAST_BIT, NO_EXACT_NUMBER, DECIMAL_WITH_ITS_TEXT, ONE_LEVEL_MORE];
    }
    for reason in [INTEGER_BY_VALUE, NO_EXACT_NUMBER, NOT_UNICODE, ONE_LEVEL_MORE] {
        assert!(met.contains(&reason), "never met: {reason}");
    }
    assert_eq!(met.contains(&LAST_BIT), !has_float_roundtrip());
    assert_eq!(met.contains(&SINGLE_PAST_ITS_RANGE), !has_float_roundtrip());
    assert_eq!(met.contains(&DECIMAL_WITH_ITS_TEXT), has_arbitrary_precision());
}

/// The crate finds the buffer of serde by the name of its type. This package builds on the oldest compiler too, where the
/// tests in `tests/serde/buffers.rs` do not.
#[test]
fn a_long_number_gets_through_a_buffer_of_serde() {
    let flat: Flat<Value> = from_str(&format!(r#"{{"a":{LONG}}}"#)).unwrap();
    assert_eq!(flat.rest["a"].to_string(), LONG);
}

#[test]
fn an_integer_type_reads_a_number_by_its_value() {
    for (text, integer) in [("1.0", 1), ("1e3", 1000), ("-0", 0)] {
        assert_eq!(from_str::<u64>(text).unwrap(), integer);
        assert!(serde_json::from_str::<u64>(text).is_err(), "{text}");
    }
}

#[test]
fn a_float_type_reads_the_nearest_float() {
    // Numbers with 17 digits from a sequence without an end, whose nearest floats the standard library knows.
    let mut state = 1_u64;
    let mut differing = 0;
    for _ in 0..2_000 {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let text = format!("{}.{:014}", 100 + state % 900, state >> 18);
        let nearest: f64 = text.parse().unwrap();
        assert_eq!(from_str::<f64>(&text).unwrap().to_bits(), nearest.to_bits(), "{text}");
        assert_eq!(from_str::<f32>(&text).unwrap().to_bits(), text.parse::<f32>().unwrap().to_bits(), "{text}");
        differing += usize::from(serde_json::from_str::<f64>(&text).unwrap().to_bits() != nearest.to_bits());
    }
    assert_eq!(differing == 0, has_float_roundtrip(), "{differing}");
    let example = serde_json::from_str::<f64>("122.416294033786585").unwrap();
    assert_eq!(
        example.to_bits() == from_str::<f64>("122.416294033786585").unwrap().to_bits(),
        has_float_roundtrip()
    );
}

#[test]
fn a_single_past_its_range_is_an_error() {
    assert!(from_str::<f32>("1e39").is_err());
    assert_eq!(serde_json::from_str::<f32>("1e39").is_ok_and(f32::is_infinite), !has_float_roundtrip());
}

#[test]
fn a_number_is_not_rounded_unless_its_type_asks_for_it() {
    for number in ["0.10000000000000001", LONG, "1e-400"] {
        let flat = format!(r#"{{"a":{number}}}"#);
        assert!(
            from_str::<Flat<f64>>(&flat).is_err() && from_str::<serde_json::Value>(number).is_err(),
            "{number}"
        );
        assert!(serde_json::from_str::<serde_json::Value>(number).is_ok(), "{number}");
        assert_eq!(serde_json::from_str::<Flat<f64>>(&flat).is_ok(), !has_arbitrary_precision(), "{number}");
    }
    let long = "100000000000000000000";
    assert_eq!(from_str::<serde_json::Value>(long).is_ok(), has_arbitrary_precision());
    assert!(serde_json::from_str::<serde_json::Value>(long).is_ok());
    assert!(from_str::<Flat<f64>>(&format!(r#"{{"a":{long}}}"#)).is_ok());
}

#[test]
fn a_decimal_is_a_float_for_any_other_type() {
    assert_eq!(from_str::<serde_json::Value>("1.50").unwrap().to_string(), "1.5");
    assert!(from_str::<Flat<f64>>(r#"{"a":1.50}"#).is_ok());
    let theirs = serde_json::from_str::<serde_json::Value>("1.50").unwrap().to_string();
    assert_eq!(theirs, if has_arbitrary_precision() { "1.50" } else { "1.5" });
    assert_eq!(serde_json::from_str::<Flat<f64>>(r#"{"a":1.50}"#).is_err(), has_arbitrary_precision());
}

#[test]
fn a_text_that_is_not_json_is_refused_whatever_reads_it() {
    for text in [&br#""\ud800""#[..], b"\"\xff\""] {
        assert!(from_slice::<IgnoredAny>(text).is_err() && from_slice::<Bytes>(text).is_err());
        assert!(serde_json::from_slice::<IgnoredAny>(text).is_ok() && serde_json::from_slice::<Bytes>(text).is_ok());
        assert!(serde_json::from_slice::<String>(text).is_err());
    }
    let tab = "\"\t\"";
    assert!(from_str::<Bytes>(tab).is_err() && serde_json::from_str::<Bytes>(tab).is_ok());
    assert!(serde_json::from_str::<IgnoredAny>(tab).is_err());
}

#[test]
fn a_type_can_have_128_levels() {
    let array = |levels: usize| format!("{}{}", "[".repeat(levels), "]".repeat(levels));
    assert!(from_str::<Untagged>(&array(128)).is_ok() && from_str::<Untagged>(&array(129)).is_err());
    assert!(serde_json::from_str::<Untagged>(&array(127)).is_ok() && serde_json::from_str::<Untagged>(&array(128)).is_err());
}

#[test]
fn a_string_with_an_escape_can_be_borrowed() {
    for text in [r#""a""#, r#""\u0061""#] {
        assert_eq!(from_value::<&str>(&Document::parse(text).unwrap()).unwrap(), "a");
    }
    assert_eq!(serde_json::from_str::<&str>(r#""a""#).unwrap(), "a");
    assert!(serde_json::from_str::<&str>(r#""\u0061""#).is_err());
}

#[test]
fn an_error_has_the_place_of_the_value() {
    let text = "{\n  \"a\": \"long\"\n}";
    let ours = |error: jstrict::Error| error.location().map(|at| (at.line(), at.column()));
    let theirs = |error: serde_json::Error| (error.line(), error.column());
    assert_eq!(ours(from_str::<Fields>(text).unwrap_err()), Some((2, 8)));
    assert_eq!(theirs(serde_json::from_str::<Fields>(text).unwrap_err()), (2, 13));
    assert_eq!(ours(from_str::<Flat<u8>>(text).unwrap_err()), Some((1, 1)));
    assert_eq!(theirs(serde_json::from_str::<Flat<u8>>(text).unwrap_err()), (3, 1));
}

#[test]
fn a_raw_value_cannot_be_read() {
    assert!(from_str::<Box<RawValue>>("[1.50]").is_err());
    assert_eq!(serde_json::from_str::<Box<RawValue>>("[1.50]").unwrap().get(), "[1.50]");
    assert_eq!(from_str::<Value>("[1.50]").unwrap().to_string(), "[1.50]");
}
