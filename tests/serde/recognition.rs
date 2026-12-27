//! Types and wrappers that ask whether a format is human readable, which is how the types of the crate know jstrict.

use jstrict::{Deserializer, NumberBuf, Serializer, Value, from_str, to_value};
use serde::{
    Deserialize,
    Deserializer as SerdeDeserializer,
    Serialize,
    Serializer as SerdeSerializer,
    de::{Error, Visitor},
    forward_to_deserialize_any,
};
use serde_path_to_error::Track;

use crate::{LONG, parse, wrappers::hand_most_on};

/// A type that asks `ASKED` times before it writes or reads the number inside, and is only right if it hears yes.
#[derive(Debug)]
struct Curious<const ASKED: usize>(NumberBuf);

impl<const ASKED: usize> Serialize for Curious<ASKED> {
    fn serialize<S: SerdeSerializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if (0..ASKED).all(|_| serializer.is_human_readable()) {
            self.0.serialize(serializer)
        } else {
            serializer.serialize_str("not readable")
        }
    }
}

#[test]
fn a_type_that_asks_before_a_number_hears_yes_and_loses_no_digit() {
    let long: NumberBuf = LONG.parse().unwrap();
    assert_eq!(to_value(&Curious::<1>(long.clone())).unwrap().to_string(), LONG);
    assert_eq!(to_value(&Curious::<2>(long.clone())).unwrap().to_string(), LONG);
    let around = (Curious::<1>(long.clone()), long.clone(), Curious::<2>(long.clone()), long);
    assert_eq!(to_value(&around).unwrap().to_string(), format!("[{LONG},{LONG},{LONG},{LONG}]"));
}

impl<'de, const ASKED: usize> Deserialize<'de> for Curious<ASKED> {
    fn deserialize<D: SerdeDeserializer<'de>>(deserializer: D) -> Result<Curious<ASKED>, D::Error> {
        if (0..ASKED).all(|_| deserializer.is_human_readable()) {
            NumberBuf::deserialize(deserializer).map(Curious)
        } else {
            Err(D::Error::custom("not readable"))
        }
    }
}

#[test]
fn a_type_that_asks_before_it_reads_a_number_hears_yes_and_loses_no_digit() {
    let text = format!("[{LONG},{LONG},{LONG}]");
    let (first, second, third): (Curious<1>, NumberBuf, Curious<2>) = from_str(&text).unwrap();
    assert_eq!([first.0.as_str(), second.as_str(), third.0.as_str()], [LONG; 3]);
}

/// A format that says what `ANSWER` says and hands everything on to `inner`.
pub(crate) struct Wrapper<S, const ANSWER: bool> {
    pub(crate) inner: S,
}

impl<S: SerdeSerializer, const ANSWER: bool> SerdeSerializer for Wrapper<S, ANSWER> {
    hand_most_on!();

    fn serialize_str(self, value: &str) -> Result<S::Ok, S::Error> {
        self.inner.serialize_str(value)
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, name: &'static str, value: &T) -> Result<S::Ok, S::Error> {
        self.inner.serialize_newtype_struct(name, value)
    }

    fn is_human_readable(&self) -> bool {
        ANSWER
    }
}

/// The error type tells that jstrict is behind the wrapper, as it does for a buffer of serde.
#[test]
fn a_wrapper_with_the_error_of_jstrict_keeps_every_digit_whatever_it_answers() {
    let text = format!(r#"[10.50,{{"a":{LONG}}},-0]"#);
    let readable = parse(&text).serialize(Wrapper::<_, true> { inner: Serializer::new() }).unwrap();
    let binary = parse(&text).serialize(Wrapper::<_, false> { inner: Serializer::new() }).unwrap();
    assert_eq!((readable.to_string(), binary.to_string()), (text.clone(), text));
}

#[test]
fn a_wrapper_that_passes_the_question_on_keeps_every_digit() {
    let value = parse(&format!(r#"{{"a":[{LONG},1.50],"a":-0}}"#));
    let mut track = Track::new();
    let wrapped = serde_path_to_error::Serializer::new(Serializer::new(), &mut track);
    assert_eq!((&value, 1).serialize(wrapped).unwrap().to_string(), format!("[{value},1]"));
}

/// A deserializer that answers yes itself and hands everything on to `inner`.
struct Reader<D> {
    inner: D,
}

impl<'de, D: SerdeDeserializer<'de>> SerdeDeserializer<'de> for Reader<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        self.inner.deserialize_any(visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

#[test]
fn a_wrapper_that_answers_itself_gives_plain_numbers() {
    let read = |text: &str| {
        Value::deserialize(Reader {
            inner: Deserializer::new(&parse(text)),
        })
        .map(|value| value.to_string())
    };
    assert_eq!(read("10.50").unwrap(), "10.5");
    assert_eq!(read("7").unwrap(), "7");
    assert!(read(LONG).unwrap_err().to_string().contains(LONG));
}

#[test]
fn a_wrapper_that_passes_the_question_on_reads_every_digit() {
    let value = parse(&format!(r#"{{"a":[{LONG},1.50],"a":-0}}"#));
    let read: Value = serde_path_to_error::deserialize(Deserializer::new(&value)).unwrap();
    assert_eq!(read.to_string(), value.to_string());
}
