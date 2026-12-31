//! A deserializer of a program that reads a `ValueRef`, renames the members and gives each error the place of its value.

use std::{collections::BTreeMap, marker::PhantomData};

use jstrict::{Array, Deserializer as JsonDeserializer, Document, Error, ErrorKind, Member, NumberBuf, Object, RawValue, Rounded, Value, ValueRef, View};
use serde::{
    Deserialize,
    Deserializer,
    de::{DeserializeOwned, DeserializeSeed, MapAccess, SeqAccess, Visitor, value::StrDeserializer},
    forward_to_deserialize_any,
};

use crate::LONG;

/// The names under which a type knows some members.
const NAMES: [(&str, &str); 2] = [("@id", "id"), ("v", "value")];

/// Reads a value whose members have other names in a type.
struct Renaming<'de> {
    value: ValueRef<'de>,
    /// The deserializer of the crate for the same value, which reads everything that has no members.
    written: JsonDeserializer<'de>,
}

impl<'de> Renaming<'de> {
    fn new(value: ValueRef<'de>) -> Renaming<'de> {
        Renaming {
            value,
            written: JsonDeserializer::new(value),
        }
    }

    /// Reads the value with `seed`, and adds its place to an error that has none.
    fn feed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        let value = self.value;
        seed.deserialize(self).map_err(|error| error.or_at(|| value.location()))
    }
}

impl<'de> Deserializer<'de> for Renaming<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value.view() {
            View::Array(array) => visitor.visit_seq(Items(array.iter())),
            View::Object(object) => visitor.visit_map(Members {
                rest: object.members(),
                open: None,
            }),
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) => self.written.deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.value.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        if JsonDeserializer::is_json_newtype(name) {
            self.written.deserialize_newtype_struct(name, visitor)
        } else {
            visitor.visit_newtype_struct(self)
        }
    }

    fn is_human_readable(&self) -> bool {
        self.written.is_human_readable()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit unit_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

/// The items of an array.
struct Items<I>(I);

impl<'de, I: Iterator<Item = ValueRef<'de>>> SeqAccess<'de> for Items<I> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        self.0.next().map(|item| Renaming::new(item).feed(seed)).transpose()
    }
}

/// The members of an object.
struct Members<'de, I> {
    rest: I,
    /// The member whose key was read last.
    open: Option<Member<'de>>,
}

impl<'de, I: Iterator<Item = Member<'de>>> MapAccess<'de> for Members<'de, I> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        self.open = self.rest.next();
        let Some(member) = self.open else { return Ok(None) };
        let name = NAMES
            .iter()
            .find(|(written, _)| *written == member.key())
            .map_or(member.key(), |(_, name)| name);
        let key = seed.deserialize(StrDeserializer::new(name));
        key.map(Some).map_err(|error: Error| error.or_at(|| member.key_location()))
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        Renaming::new(self.open.take().unwrap().value()).feed(seed)
    }
}

/// Reads a type from `value` under the names that it knows.
fn read<'a, T: DeserializeOwned>(value: impl Into<ValueRef<'a>>) -> Result<T, Error> {
    Renaming::new(value.into()).feed(PhantomData)
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entity {
    id: String,
    #[serde(default)]
    speeds: Vec<Speed>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Speed {
    value: u8,
}

#[test]
fn an_error_has_the_place_of_the_innermost_value_and_its_path_as_written() {
    let fitting = Document::parse(r#"{"@id": "a", "speeds": [{"v": 5}]}"#).unwrap();
    let entity = Entity {
        id: "a".into(),
        speeds: vec![Speed { value: 5 }],
    };
    assert_eq!(read::<Entity>(&fitting), Ok(entity));
    for (text, path, at) in [
        (r#"{"@id": "a", "speeds": [{"v": 5}, {"v": 300}]}"#, "/speeds/1/v", "300"),
        (r#"{"@id": "a", "speeds": [{"v": 5}, {}]}"#, "/speeds/1", "{}"),
        (r#"{"@id": "a", "speeds": 7}"#, "/speeds", "7"),
        (r#"{"@id": 7}"#, "/@id", "7"),
        (r#"{"@id": "a", "speed": []}"#, "/speed", r#""speed""#),
        (r#"{"speeds": []}"#, "", r#"{"speeds": []}"#),
    ] {
        let document = Document::parse(text).unwrap();
        let error = read::<Entity>(&document).unwrap_err();
        let location = error.location().unwrap();
        assert_eq!((error.kind(), location.path_in(text).as_str()), (ErrorKind::Serde, path), "{error}");
        assert_eq!(text.get(location.span().range()), Some(at), "{error}");
        // A value has no places.
        let without = read::<Entity>(&Value::from(&document)).unwrap_err();
        assert_eq!((without.location(), without.to_string()), (None, format!("{error:#}")));
    }
}

/// A newtype struct around a type with renamed members.
#[derive(Debug, PartialEq, Deserialize)]
struct Fast(Speed);

/// Every type that takes JSON as it is, next to one that does not.
#[derive(Debug, Deserialize)]
struct Kept {
    fast: Fast,
    value: Value,
    array: Array,
    object: Object,
    number: NumberBuf,
    raw: Box<RawValue>,
    rounded: Rounded<Value>,
}

#[test]
fn a_type_of_the_crate_gets_its_json_unchanged_and_a_newtype_struct_the_new_names() {
    let inner = format!(r#"{{ "v": [{{"@id": {LONG}}}] }}"#);
    let text = format!(r#"{{"fast": {{"v": 5}}, "v": {inner}, "array": [{inner}], "object": {inner}, "number": {LONG}, "raw": {inner}, "rounded": {inner}}}"#);
    let kept: Kept = read(&Document::parse(&text).unwrap()).unwrap();
    let expected = Value::parse(&inner).unwrap();
    assert_eq!(kept.fast, Fast(Speed { value: 5 }));
    assert!(kept.value.is_identical(&expected) && kept.rounded.get().is_identical(&expected));
    assert!(kept.array.first().is_some_and(|item| item.is_identical(&expected)));
    assert_eq!(kept.object.to_string(), expected.to_string());
    assert_eq!((kept.number.as_str(), kept.raw.as_str()), (LONG, inner.as_str()));
}

/// The members that a type has no field for.
#[derive(Debug, Deserialize)]
struct Rest {
    id: String,
    #[serde(flatten)]
    numbers: BTreeMap<String, NumberBuf>,
}

/// A buffer of serde knows by the type of the error that the crate is on the other side.
#[test]
fn a_number_behind_a_buffer_keeps_every_digit() {
    let document = Document::parse(format!(r#"{{"@id": "a", "v": {LONG}, "half": 0.5}}"#)).unwrap();
    let rest: Rest = read(&document).unwrap();
    let numbers: Vec<_> = rest.numbers.iter().map(|(name, number)| (name.as_str(), number.as_str())).collect();
    assert_eq!((rest.id.as_str(), numbers.as_slice()), ("a", [("half", "0.5"), ("value", LONG)].as_slice()));
}
