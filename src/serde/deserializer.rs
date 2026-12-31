//! Reads any type from a value or a document.
//!
//! [`Deserializer`] shows one value to the visitor of a type. `containers` goes through the items of an array and the
//! members of an object, `key` reads a key, and `variant` reads the variant of an enum. `number` picks the Rust number
//! that a visitor gets.
//!
//! An error has the location of the innermost value that didn't fit, so each value adds its own location to an error
//! that doesn't have one yet. A type can ignore the errors of its parts and carry on, or collect them, so every value
//! may end up with an error of its own. That's fine, because a document finds the locations of many values in time
//! linear in its text.

mod containers;
pub(super) mod key;
pub(super) mod number;
mod variant;

use crate::{
    error::Error,
    serde::{depth::Depth, deserializer::variant::Variant, json_text, plain_number::Decimals, recognition::Questions},
    value_ref::{ValueRef, View},
};
use serde_core::{
    Deserializer as SerdeDeserializer,
    de::{DeserializeSeed, Error as _, Unexpected, Visitor},
    forward_to_deserialize_any,
};

/// Reads a document or a value through serde.
///
/// You need it when some code asks for a serde deserializer, for example to run a `DeserializeSeed` or to put a wrapper
/// from another crate around it. For everything else, [`from_value`](crate::from_value) is shorter. If you write a
/// wrapper yourself, [`is_json_newtype`](Deserializer::is_json_newtype) tells you what to leave alone.
///
/// ```
/// use jstrict::{Deserializer, Document};
/// use serde::Deserialize;
///
/// let doc = Document::parse(r#"["a", "b"]"#)?;
/// let names = Vec::<&str>::deserialize(Deserializer::new(&doc))?;
/// assert_eq!(names, ["a", "b"]);
/// # Ok::<(), jstrict::Error>(())
/// ```
#[derive(Debug)]
pub struct Deserializer<'a> {
    /// The value to read.
    value: ValueRef<'a>,
    /// How deep it is in the whole value.
    depth: Depth,
    /// What a type gets that takes any number, for one that no Rust number stands for.
    decimals: Decimals,
    /// How the crate's types recognize this deserializer.
    questions: Questions,
}

impl<'a> Deserializer<'a> {
    /// Creates a deserializer for a document, a value or a part of one.
    ///
    /// ```
    /// use jstrict::{Deserializer, json};
    /// use serde::Deserialize;
    ///
    /// let value = json!({"port": 8080});
    /// let port = u16::deserialize(Deserializer::new(value.get_required("port")?))?;
    /// assert_eq!(port, 8080);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn new(value: impl Into<ValueRef<'a>>) -> Deserializer<'a> {
        Deserializer::at(value.into(), Depth::of_a_type(), Decimals::Exact)
    }

    /// Gives a type that takes any number the nearest `f64`, if no Rust number is exactly the one in the JSON.
    ///
    /// Without it, that's an error. A field of the type `f64` gets the nearest one anyway, and a [`Number`], a
    /// [`Value`] or an integer the exact one, so this only matters for types that take whatever comes. Those are the
    /// value types of other crates such as `serde_json::Value`, visitors that call `deserialize_any`, and everything
    /// inside of an enum with `serde(untagged)` or beside a field with `serde(flatten)`, where even a [`Number`] is
    /// rounded. An integer that needs more than 64 bits becomes an `f64` too, because most of these types have nothing
    /// larger. A number past the range of an `f64` is still an error.
    ///
    /// ```
    /// use jstrict::{Deserializer, Document};
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize)]
    /// #[serde(untagged)]
    /// enum Position {
    ///     Named(String),
    ///     At(f64, f64),
    /// }
    ///
    /// let doc = Document::parse("[122.416294033786585, 37.8]")?;
    /// match Position::deserialize(Deserializer::new(&doc).rounded())? {
    ///     Position::At(x, y) => assert_eq!((x, y), (122.41629403378658, 37.8)),
    ///     Position::Named(name) => panic!("{name} is a name"),
    /// }
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// [`Number`]: crate::Number
    /// [`Value`]: crate::Value
    #[must_use]
    pub fn rounded(self) -> Deserializer<'a> {
        Deserializer {
            decimals: Decimals::Rounded,
            ..self
        }
    }

    /// Whether a type of this crate asks for JSON as it is by calling `deserialize_newtype_struct` with this `name`.
    ///
    /// You need it in a deserializer of your own that changes what it reads, such as names or strings, and has one of
    /// these inside. A [`Value`], an [`Array`], an [`Object`], a [`NumberBuf`], a [`RawValue`] and a [`Rounded`] in
    /// your type ask for all of their JSON at once. Pass such a name on to the `Deserializer` together with the visitor,
    /// and they get the JSON unchanged. If you treat it like any other newtype struct, you may change a string and miss
    /// the strings inside of an array.
    ///
    /// Compare names with this method only. Which names there are, and what the visitor gets, can change in any release.
    ///
    /// The types only ask this way if your `is_human_readable` passes the question on, as it does here. Otherwise they
    /// read their JSON from you part by part, which a `&RawValue` can't do.
    ///
    /// ```
    /// use jstrict::{Deserializer, Error, Value, ValueRef, json};
    /// use serde::{Deserialize, de::Visitor, forward_to_deserialize_any};
    ///
    /// /// Reads a string without the spaces around it.
    /// struct Trimmed<'a> {
    ///     value: ValueRef<'a>,
    ///     json: Deserializer<'a>,
    /// }
    ///
    /// impl<'a> Trimmed<'a> {
    ///     fn new(value: &'a Value) -> Trimmed<'a> {
    ///         Trimmed {
    ///             value: value.into(),
    ///             json: Deserializer::new(value),
    ///         }
    ///     }
    /// }
    ///
    /// impl<'de> serde::Deserializer<'de> for Trimmed<'de> {
    ///     type Error = Error;
    ///
    ///     fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
    ///         match self.value.as_str() {
    ///             Some(text) => visitor.visit_borrowed_str(text.trim()),
    ///             None => self.json.deserialize_any(visitor),
    ///         }
    ///     }
    ///
    ///     fn deserialize_newtype_struct<V: Visitor<'de>>(
    ///         self,
    ///         name: &'static str,
    ///         visitor: V,
    ///     ) -> Result<V::Value, Error> {
    ///         if Deserializer::is_json_newtype(name) {
    ///             self.json.deserialize_newtype_struct(name, visitor)
    ///         } else {
    ///             visitor.visit_newtype_struct(self)
    ///         }
    ///     }
    ///
    ///     fn is_human_readable(&self) -> bool {
    ///         self.json.is_human_readable()
    ///     }
    ///
    ///     forward_to_deserialize_any! {
    ///         bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
    ///         bytes byte_buf option unit unit_struct seq tuple tuple_struct map
    ///         struct enum identifier ignored_any
    ///     }
    /// }
    ///
    /// let name = json!(" Ada ");
    /// assert_eq!(String::deserialize(Trimmed::new(&name))?, "Ada");
    /// assert_eq!(Value::deserialize(Trimmed::new(&name))?, " Ada ");
    /// # Ok::<(), Error>(())
    /// ```
    ///
    /// [`Array`]: crate::Array
    /// [`NumberBuf`]: crate::NumberBuf
    /// [`Object`]: crate::Object
    /// [`RawValue`]: crate::RawValue
    /// [`Rounded`]: crate::Rounded
    /// [`Value`]: crate::Value
    #[must_use]
    pub fn is_json_newtype(name: &str) -> bool {
        json_text::is_asked_for_by(name)
    }

    /// Creates a deserializer for a part at `depth`.
    fn at(value: ValueRef<'a>, depth: Depth, decimals: Decimals) -> Deserializer<'a> {
        Deserializer {
            value,
            depth,
            decimals,
            questions: Questions::default(),
        }
    }

    /// Runs `read` on the value. If it fails with an error that has no location, the error gets the location of the
    /// value.
    fn locate<T>(self, read: impl FnOnce(Deserializer<'a>) -> Result<T, Error>) -> Result<T, Error> {
        let value = self.value;
        read(self).map_err(|error| error.or_at(|| value.location()))
    }

    /// Reads the value with `seed`. A type can refuse what this deserializer has handed it, and that error is about the
    /// value too, so it also gets the location.
    pub(super) fn feed<T: DeserializeSeed<'a>>(self, seed: T) -> Result<T::Value, Error> {
        self.locate(|value| seed.deserialize(value))
    }

    /// Shows the value to `visitor` as what it is.
    fn show<V: Visitor<'a>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value.view() {
            View::Null => visitor.visit_unit(),
            View::Bool(bool) => visitor.visit_bool(bool),
            View::Number(number) => number::show(number, self.decimals, visitor),
            View::String(string) => visitor.visit_borrowed_str(string),
            View::Array(array) => containers::show_items(array, self.inside()?, self.decimals, visitor),
            View::Object(object) => containers::show_members(object, self.inside()?, self.decimals, visitor),
        }
    }

    /// Returns the depth of the items or members of an array or object at this depth.
    fn inside(&self) -> Result<Depth, Error> {
        self.depth.deeper().map_err(Error::custom)
    }

    /// Returns the deserializer for the same value inside an option or a newtype struct.
    fn wrapped(&self) -> Result<Deserializer<'a>, Error> {
        let depth = self.depth.wrapped().map_err(Error::custom)?;
        Ok(Deserializer::at(self.value, depth, self.decimals))
    }
}

/// The methods for the number types, each with the function in `number` that shows a number to such a type.
macro_rules! deserialize_numbers {
    ($($method:ident $show:ident;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.locate(|value| match value.value.as_number() {
                Some(number) => number::$show(number, visitor),
                None => value.show(visitor),
            })
        }
    )*};
}

impl<'de> SerdeDeserializer<'de> for Deserializer<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.locate(|value| value.show(visitor))
    }

    deserialize_numbers! {
        deserialize_i8 show_as_integer;
        deserialize_i16 show_as_integer;
        deserialize_i32 show_as_integer;
        deserialize_i64 show_as_integer;
        deserialize_i128 show_as_integer;
        deserialize_u8 show_as_integer;
        deserialize_u16 show_as_integer;
        deserialize_u32 show_as_integer;
        deserialize_u64 show_as_integer;
        deserialize_u128 show_as_integer;
        deserialize_f32 show_as_f32;
        deserialize_f64 show_as_f64;
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.locate(|value| {
            if value.value.is_null() {
                visitor.visit_none()
            } else {
                visitor.visit_some(value.wrapped()?)
            }
        })
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        self.locate(|value| {
            if name == json_text::RAW_NAME {
                return match value.value.source() {
                    Some(source) => visitor.visit_borrowed_bytes(source.as_bytes()),
                    None => visitor.visit_byte_buf(value.value.to_string().into_bytes()),
                };
            }
            if name != json_text::NAME && name != json_text::NUMBER_NAME {
                return visitor.visit_newtype_struct(value.wrapped()?);
            }
            match value.value.view() {
                View::Null | View::Bool(_) | View::String(_) => value.show(visitor),
                View::Number(number) => visitor.visit_bytes(number.as_str().as_bytes()),
                View::Array(_) | View::Object(_) => visitor.visit_bytes(json_text::of(value.value).as_bytes()),
            }
        })
    }

    fn deserialize_enum<V: Visitor<'de>>(self, _name: &'static str, _variants: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        self.locate(|value| match Variant::of(value.value, value.depth, value.decimals)? {
            Some(variant) => visitor.visit_enum(variant),
            None => value.show(visitor),
        })
    }

    /// Reads the name of a field or a variant, which has to be a string in JSON. serde would also accept a number and
    /// take it as the index of the field or variant in the Rust type, but that order isn't part of the data.
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.locate(|value| match value.value.as_str() {
            Some(name) => visitor.visit_borrowed_str(name),
            None => Err(Error::invalid_type(Unexpected::Other(value.value.kind().with_article()), &visitor)),
        })
    }

    /// Skips the value, however deep it is.
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool char str string bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
    }

    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}
