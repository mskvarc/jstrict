//! How a wrapper of the deserializer tells a type that takes JSON as it is.

use jstrict::{Array, Deserializer, Document, Error, NumberBuf, Object, RawValue, Rounded, Value};
use serde::{
    Deserialize,
    de::{Error as _, Visitor},
    forward_to_deserialize_any,
};

/// Hands a type nothing but the JSON that it asks for by the name of a newtype struct.
struct OnlyJson<'a>(Deserializer<'a>);

impl<'de> serde::Deserializer<'de> for OnlyJson<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Error> {
        Err(Error::custom("not asked by name"))
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        if Deserializer::is_json_newtype(name) {
            self.0.deserialize_newtype_struct(name, visitor)
        } else {
            self.deserialize_any(visitor)
        }
    }

    fn is_human_readable(&self) -> bool {
        self.0.is_human_readable()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

#[test]
fn a_type_that_takes_json_as_it_is_asks_by_a_name_that_a_wrapper_can_tell() {
    /// Any type of a program.
    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "never made")]
    struct Named(String);

    let text = r#"[ 1.50, {"a": "\u0041", "a": 1e400} ]"#;
    let (array, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
    let written = value.to_string();
    let read = || OnlyJson(Deserializer::new(&array));
    assert!(Value::deserialize(read()).unwrap().is_identical(&value));
    assert!(Rounded::<Value>::deserialize(read()).unwrap().get().is_identical(&value));
    assert_eq!(Value::from(Array::deserialize(read()).unwrap()).to_string(), written);
    assert_eq!(
        [
            Box::<RawValue>::deserialize(read()).unwrap().as_str(),
            <&RawValue>::deserialize(read()).unwrap().as_str()
        ],
        [text; 2]
    );
    let object = Document::parse(r#"{"a": "b"}"#).unwrap();
    assert_eq!(Object::deserialize(OnlyJson(Deserializer::new(&object))).unwrap().len(), 1);
    let number = Document::parse("1.50").unwrap();
    assert_eq!(NumberBuf::deserialize(OnlyJson(Deserializer::new(&number))).unwrap().as_str(), "1.50");
    let string = Document::parse(r#""b""#).unwrap();
    assert_eq!(Value::deserialize(OnlyJson(Deserializer::new(&string))).unwrap(), "b");
    assert!(String::deserialize(OnlyJson(Deserializer::new(&string))).is_err());
    assert!(Named::deserialize(OnlyJson(Deserializer::new(&string))).is_err());
}
