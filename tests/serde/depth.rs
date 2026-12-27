//! Values and types with many levels, on the stack that a thread gets.

use std::{collections::BTreeMap, fmt};

use jstrict::{Document, ErrorKind, Value, from_str, from_value, to_string, to_value};
use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
    de::{Visitor, value},
    forward_to_deserialize_any,
    ser::SerializeMap,
};
use serde_json::value::RawValue;

use crate::{nested, on_the_stack_of_a_thread};

/// A type of a program that holds any JSON.
#[derive(Serialize, Deserialize)]
struct Holder {
    json: Value,
}

#[test]
fn a_value_of_any_depth_goes_into_a_value_and_back() {
    on_the_stack_of_a_thread(|| {
        for levels in [1, 127, 128, 129, 5_000, 100_000] {
            let json = nested(levels);
            let text = json.to_string();
            let held = to_value(&Holder { json }).unwrap();
            assert_eq!(held.to_string(), format!(r#"{{"json":{text}}}"#));
            assert_eq!(to_value(&Document::parse(&text).unwrap()).unwrap().to_string(), text);
            assert_eq!(from_value::<Holder>(&held).unwrap().json.to_string(), text);
            assert_eq!(from_value::<Value>(&Document::parse(&text).unwrap()).unwrap().to_string(), text);
        }
    });
}

#[test]
fn another_format_gets_128_levels_and_no_more() {
    on_the_stack_of_a_thread(|| {
        assert_eq!(serde_json::to_string(&nested(128)).unwrap(), nested(128).to_string().replace("1.50", "1.5"));
        assert!(rmp_serde::to_vec(&nested(128)).is_ok());
        for levels in [129, 5_000, 100_000] {
            assert!(serde_json::to_string(&nested(levels)).unwrap_err().to_string().contains("128 levels"));
            assert!(rmp_serde::to_vec(&nested(levels)).unwrap_err().to_string().contains("128 levels"));
        }
    });
}

/// A type with itself inside.
#[derive(Serialize, Deserialize)]
enum Chain {
    End,
    Array([Box<Chain>; 1]),
    Tuple(Box<Chain>, u8),
    Struct { next: Box<Chain> },
    Newtype(Box<Chain>),
}

impl Chain {
    /// A chain whose value has `levels` levels, with each of the variants in it.
    fn of(levels: usize) -> Chain {
        let mut chain = Chain::End;
        let mut done = 0;
        while done < levels {
            // The object around a variant is a level of its own.
            (chain, done) = match (levels - done) % 5 {
                1 | 3 => (Chain::Newtype(Box::new(chain)), done + 1),
                0 => (Chain::Array([Box::new(chain)]), done + 2),
                4 => (Chain::Tuple(Box::new(chain), 0), done + 2),
                _ => (Chain::Struct { next: Box::new(chain) }, done + 2),
            };
        }
        chain
    }
}

/// The number of levels of `value`, which is a chain.
fn levels(value: &Value) -> usize {
    value.to_string().bytes().filter(|byte| matches!(byte, b'[' | b'{')).count()
}

#[test]
fn a_type_gets_128_levels_and_no_more() {
    on_the_stack_of_a_thread(|| {
        for depth in [1, 2, 127, 128] {
            let value = to_value(&Chain::of(depth)).unwrap();
            assert_eq!(levels(&value), depth);
            assert_eq!(to_value(&from_value::<Chain>(&value).unwrap()).unwrap().to_string(), value.to_string());
        }
        for depth in [129, 130, 1_000] {
            assert_eq!(to_value(&Chain::of(depth)).unwrap_err().kind(), ErrorKind::Serde, "{depth}");
        }
        // A value inside a type counts for itself.
        let mut deep = to_value(&nested(5_000)).unwrap();
        for _ in 0..3 {
            deep = to_value(&[deep]).unwrap();
        }
        assert_eq!(levels(&deep), 5_003);
    });
}

/// Arrays inside of each other with a part in the innermost one.
struct Around<'a, T>(usize, &'a T);

impl<T: Serialize> Serialize for Around<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.checked_sub(1) {
            Some(levels) => serializer.collect_seq([Around(levels, self.1)]),
            None => self.1.serialize(serializer),
        }
    }
}

/// Bytes, which are an array of numbers in JSON.
struct Bytes;

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&[0, 1])
    }
}

#[test]
fn what_becomes_an_array_is_a_level_and_what_stands_for_a_value_is_none() {
    assert!(to_value(&Around(127, &Bytes)).is_ok() && to_value(&Around(128, &Bytes)).is_err());
    assert!(to_value(&Around(127, &[0])).is_ok() && to_value(&Around(128, &[0])).is_err());
    let number: serde_json::Number = serde_json::from_str("1.50").unwrap();
    let raw = RawValue::from_string("[[1.50]]".into()).unwrap();
    for part in [
        to_value(&Around(128, &number)),
        to_value(&Around(128, &raw)),
        to_value(&Around(128, &nested(5_000))),
    ] {
        assert!(part.unwrap().to_string().contains("1.50"));
    }
}

/// The JSON text of a [`Chain`] with `levels` levels.
fn chain(levels: usize) -> String {
    format!(r#"{}"End"{}"#, r#"{"Newtype":"#.repeat(levels), "}".repeat(levels))
}

#[test]
fn a_type_reads_128_levels_and_no_more() {
    on_the_stack_of_a_thread(|| {
        assert!(from_str::<Chain>(&chain(128)).is_ok());
        for levels in [129, 100_000] {
            let error = from_str::<Chain>(&chain(levels)).err().unwrap();
            assert_eq!(error.kind(), ErrorKind::Serde);
            // The place is that of the first value that is too deep.
            assert_eq!(error.location().map(|at| at.span().start()), Some(128 * r#"{"Newtype":"#.len()));
        }
    });
}

#[test]
fn a_type_of_another_crate_reads_128_levels_and_no_more() {
    on_the_stack_of_a_thread(|| {
        assert!(from_value::<serde_json::Value>(&nested(128)).is_ok());
        assert_eq!(from_value::<serde_json::Value>(&nested(129)).unwrap_err().kind(), ErrorKind::Serde);
    });
}

#[test]
fn what_a_type_ignores_can_have_any_depth() {
    #[derive(Deserialize, Debug)]
    struct Empty {}

    on_the_stack_of_a_thread(|| {
        assert!(from_str::<Empty>(&format!(r#"{{"a":{}}}"#, nested(100_000))).is_ok());
    });
}

#[test]
fn a_value_from_another_format_gets_128_levels_and_no_more() {
    /// Arrays without a number in them, which every format gives.
    fn arrays(levels: usize) -> Value {
        crate::parse(&format!("{}{}", "[".repeat(levels), "]".repeat(levels)))
    }

    /// The bytes of `levels` arrays in `MessagePack`, where 0x91 starts an array of one item and 0x90 is an empty one.
    fn bytes(levels: usize) -> Vec<u8> {
        let mut bytes = vec![0x91; levels - 1];
        bytes.push(0x90);
        bytes
    }

    on_the_stack_of_a_thread(|| {
        assert_eq!(rmp_serde::from_slice::<Value>(&bytes(128)).unwrap(), arrays(128));
        assert!(rmp_serde::from_slice::<Value>(&bytes(129)).unwrap_err().to_string().contains("128 levels"));
        // serde_json stops one level earlier.
        assert_eq!(serde_json::from_str::<Value>(&arrays(127).to_string()).unwrap(), arrays(127));
        assert!(serde_json::from_str::<Value>(&arrays(129).to_string()).is_err());
    });
}

/// A type that has itself inside of an option or a newtype struct, without an end and without a level of JSON.
struct Endless {
    is_option: bool,
}

impl Serialize for Endless {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_option {
            serializer.serialize_some(self)
        } else {
            serializer.serialize_newtype_struct("Endless", self)
        }
    }
}

/// A format whose document is the same without an end.
impl<'de> Deserializer<'de> for Endless {
    type Error = value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, value::Error> {
        if self.is_option {
            visitor.visit_some(self)
        } else {
            visitor.visit_newtype_struct(self)
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

/// A type that asks for itself inside of an option, or of a newtype struct if `IS_OPTION` is false, until it gets `null`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Asking<const IS_OPTION: bool>;

impl<'de, const IS_OPTION: bool> Deserialize<'de> for Asking<IS_OPTION> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Asking<IS_OPTION>, D::Error> {
        if IS_OPTION {
            deserializer.deserialize_option(Asking)
        } else {
            deserializer.deserialize_newtype_struct("Asking", Asking)
        }
    }
}

impl<'de, const IS_OPTION: bool> Visitor<'de> for Asking<IS_OPTION> {
    type Value = Asking<IS_OPTION>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("null")
    }

    fn visit_none<E>(self) -> Result<Asking<IS_OPTION>, E> {
        Ok(Asking)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Asking<IS_OPTION>, D::Error> {
        Asking::deserialize(deserializer)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Asking<IS_OPTION>, D::Error> {
        Asking::deserialize(deserializer)
    }
}

/// Checks that a value and a key are refused for [`Asking`].
fn assert_stops<const IS_OPTION: bool>() {
    let value = from_str::<Asking<IS_OPTION>>("1").unwrap_err();
    let key = from_str::<BTreeMap<Asking<IS_OPTION>, u8>>(r#"{"a":1}"#).unwrap_err();
    for error in [value, key] {
        assert!(
            error.to_string().contains("options and newtype structs around a value") && error.location().is_some(),
            "{error}"
        );
    }
}

/// A key that is an object with the same key, without an end. A key can be an object while it is written, because a type of
/// another crate can stand for a text that way.
struct Key {
    how: Wrapper,
}

/// An object with such a key.
struct Outer(Wrapper);

impl Serialize for Outer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(&Key { how: self.0 }, &0)?;
        map.end()
    }
}

/// What the object in the key is wrapped in.
#[derive(Clone, Copy, Debug)]
enum Wrapper {
    /// Nothing.
    Nothing,
    /// An option.
    Some,
    /// A newtype struct.
    Newtype,
    /// The variant of an enum.
    Variant,
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.how {
            Wrapper::Nothing => Outer(self.how).serialize(serializer),
            Wrapper::Some => serializer.serialize_some(self),
            Wrapper::Newtype => serializer.serialize_newtype_struct("Key", self),
            Wrapper::Variant => serializer.serialize_newtype_variant("Key", 0, "Key", self),
        }
    }
}

/// A key has the depth of what is around it, in the value and in the text of a type.
#[test]
fn a_key_without_an_end_is_an_error() {
    on_the_stack_of_a_thread(|| {
        for how in [Wrapper::Nothing, Wrapper::Some, Wrapper::Newtype, Wrapper::Variant] {
            for error in [to_value(&Outer(how)).unwrap_err(), to_string(&Outer(how)).unwrap_err()] {
                assert_eq!(error.kind(), ErrorKind::Serde, "{how:?}: {error}");
            }
        }
    });
}

/// Each of these aborted the program if nobody counted.
#[test]
fn options_and_newtype_structs_without_an_end_are_an_error() {
    on_the_stack_of_a_thread(|| {
        for is_option in [true, false] {
            let error = to_value(&Endless { is_option }).unwrap_err();
            assert_eq!(
                (error.kind(), error.to_string().contains("options and newtype structs around a value")),
                (ErrorKind::Serde, true),
                "{error}"
            );
            let error = Value::deserialize(Endless { is_option }).unwrap_err();
            assert!(error.to_string().contains("options and newtype structs around a value"), "{error}");
        }
        assert_eq!(from_str::<Asking<true>>("null").unwrap(), Asking);
        assert_stops::<true>();
        assert_stops::<false>();
        let text = format!("{}1{}", "Some(".repeat(1_000_000), ")".repeat(1_000_000));
        let ron = ron::Options::default().without_recursion_limit();
        assert!(ron.from_str::<Value>(&text).unwrap_err().to_string().contains("more than 128 options"));
        // As many levels as there may be, with an option around each.
        let options = |levels: usize| format!("{}{}", "Some([".repeat(levels), "])".repeat(levels));
        assert_eq!(levels(&ron.from_str(&options(128)).unwrap()), 128);
        assert!(ron.from_str::<Value>(&options(129)).is_err());
    });
}

/// A node with three options and newtype structs around the next one.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Node {
    next: Inner,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Inner(Option<Shared>);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Shared(Box<Node>);

#[test]
fn options_and_newtype_structs_are_no_levels() {
    on_the_stack_of_a_thread(|| {
        let nodes = |count: usize| {
            (1..count).fold(Node { next: Inner(None) }, |node, _| Node {
                next: Inner(Some(Shared(Box::new(node)))),
            })
        };
        let value = to_value(&nodes(128)).unwrap();
        assert_eq!(levels(&value), 128);
        assert_eq!(from_value::<Node>(&value).unwrap(), nodes(128));
        assert!(to_value(&nodes(129)).unwrap_err().to_string().contains("128 levels"));
    });
}
