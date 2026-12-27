//! Types that write their parts through a wrapper of the serializer, which can change what goes through it.

use std::collections::BTreeMap;

use jstrict::{NumberBuf, RawValue};
use serde::{Serialize, Serializer};

use crate::{
    parse,
    through_a_value::{refused, text},
};

/// The types and the methods of a wrapper whose field `inner` gets what comes in. A string, a newtype struct and the question
/// whether the format is human readable are left out.
macro_rules! hand_most_on {
    () => {
        type Ok = S::Ok;
        type Error = S::Error;
        type SerializeSeq = S::SerializeSeq;
        type SerializeTuple = S::SerializeTuple;
        type SerializeTupleStruct = S::SerializeTupleStruct;
        type SerializeTupleVariant = S::SerializeTupleVariant;
        type SerializeMap = S::SerializeMap;
        type SerializeStruct = S::SerializeStruct;
        type SerializeStructVariant = S::SerializeStructVariant;

        crate::wrappers::hand_on! {
            serialize_bool(value: bool) -> S::Ok;
            serialize_i8(value: i8) -> S::Ok;
            serialize_i16(value: i16) -> S::Ok;
            serialize_i32(value: i32) -> S::Ok;
            serialize_i64(value: i64) -> S::Ok;
            serialize_i128(value: i128) -> S::Ok;
            serialize_u8(value: u8) -> S::Ok;
            serialize_u16(value: u16) -> S::Ok;
            serialize_u32(value: u32) -> S::Ok;
            serialize_u64(value: u64) -> S::Ok;
            serialize_u128(value: u128) -> S::Ok;
            serialize_f32(value: f32) -> S::Ok;
            serialize_f64(value: f64) -> S::Ok;
            serialize_char(value: char) -> S::Ok;
            serialize_bytes(value: &[u8]) -> S::Ok;
            serialize_none() -> S::Ok;
            serialize_unit() -> S::Ok;
            serialize_unit_struct(name: &'static str) -> S::Ok;
            serialize_unit_variant(name: &'static str, index: u32, variant: &'static str) -> S::Ok;
            serialize_seq(len: Option<usize>) -> S::SerializeSeq;
            serialize_tuple(len: usize) -> S::SerializeTuple;
            serialize_tuple_struct(name: &'static str, len: usize) -> S::SerializeTupleStruct;
            serialize_tuple_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> S::SerializeTupleVariant;
            serialize_map(len: Option<usize>) -> S::SerializeMap;
            serialize_struct(name: &'static str, len: usize) -> S::SerializeStruct;
            serialize_struct_variant(name: &'static str, index: u32, variant: &'static str, len: usize) -> S::SerializeStructVariant;
        }

        fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<S::Ok, S::Error> {
            value.serialize(self)
        }

        fn serialize_newtype_variant<T: ?Sized + Serialize>(self, name: &'static str, index: u32, variant: &'static str, value: &T) -> Result<S::Ok, S::Error> {
            self.inner.serialize_newtype_variant(name, index, variant, value)
        }
    };
}

/// The methods of a wrapper that hand one value on.
macro_rules! hand_on {
    ($($method:ident($($argument:ident: $type:ty),*) -> $result:ty;)*) => {$(
        fn $method(self, $($argument: $type),*) -> Result<$result, S::Error> {
            self.inner.$method($($argument),*)
        }
    )*};
}

pub(crate) use hand_most_on;
pub(crate) use hand_on;

/// A serializer that keeps the first characters of each string, and passes everything else on.
struct Shortening<S> {
    inner: S,
    most: usize,
}

impl<S: Serializer> Serializer for Shortening<S> {
    hand_most_on!();

    fn serialize_str(self, value: &str) -> Result<S::Ok, S::Error> {
        self.inner.serialize_str(&value.chars().take(self.most).collect::<String>())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<S::Ok, S::Error> {
        let most = self.most;
        self.inner.serialize_newtype_struct(name, &Shortened { value, most })
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

/// What a type writes, with short strings.
struct Shortened<'a, T: ?Sized> {
    value: &'a T,
    most: usize,
}

impl<T: ?Sized + Serialize> Serialize for Shortened<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let most = self.most;
        self.value.serialize(Shortening { inner: serializer, most })
    }
}

/// `value` through a wrapper that keeps `most` characters of a string.
fn shortened<T: ?Sized>(value: &T, most: usize) -> Shortened<'_, T> {
    Shortened { value, most }
}

/// Every text of a type of the crate goes through the wrapper as a string, so it is cut too.
#[test]
fn a_text_that_a_wrapper_has_cut_is_the_error_that_its_value_gives() {
    let raw = RawValue::parse("[1, 2]").unwrap();
    let number: NumberBuf = "-0.50".parse().unwrap();
    assert!(refused(&shortened(&parse(r#"["secret"]"#), 3)).contains("not JSON"));
    assert!(refused(&shortened(&number, 3)).contains("not JSON"));
    assert!(refused(&shortened(raw, 3)).contains("not JSON"));
    assert!(refused(&[(1, shortened(raw, 0))]).contains("not JSON"));
    // What is left can be JSON by chance.
    assert_eq!(text(&shortened(&number, 4)), "-0.5");
    assert_eq!(text(&shortened("secret", 3)), r#""sec""#);
}

#[test]
fn a_text_that_a_wrapper_leaves_alone_is_that_of_the_value() {
    let value = parse(r#"{"a":[1.50,"b"],"a":-0}"#);
    let number: NumberBuf = "1.50".parse().unwrap();
    let raw = RawValue::parse("[ 1.50, \"\\u0041\" ]").unwrap();
    assert_eq!(text(&shortened(&(&value, &number), 100)), format!("[{value},1.50]"));
    assert_eq!(text(&shortened(raw, 100)), r#"[1.50,"A"]"#);
    assert_eq!(text(&BTreeMap::from([("a", shortened(raw, 100))])), r#"{"a":[1.50,"A"]}"#);
}

/// A program can use the name of the crate's own struct, and gets no text through without a check.
#[test]
fn a_struct_with_the_private_name_has_to_have_a_text_that_is_json() {
    #[derive(Serialize)]
    #[serde(rename = "jstrict::Value")]
    struct Named(&'static str);

    assert_eq!(text(&[Named(" [ 1.50 ]"), Named("null")]), "[[1.50],null]");
    for wrong in ["", "\n} no JSON", "[1", "1 2"] {
        assert!(refused(&[Named(wrong)]).contains("not JSON"), "{wrong}");
    }
}
