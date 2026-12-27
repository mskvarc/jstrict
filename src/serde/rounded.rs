//! JSON that may be rounded on its way through another format, because the type says so.

use crate::{
    number::{Number, NumberBuf},
    serde::{
        deserialize,
        json_text,
        plain_number::Decimals,
        serialize::{self, serialize_number},
    },
    value::{Array, Object, Value},
    value_ref::ValueRef,
};
use serde_core::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
    de::{DeserializeSeed, Error as _},
};

/// JSON whose numbers may be rounded when it goes through another format than jstrict.
///
/// Another text format such as `serde_json`, YAML or TOML reads a decimal into an `f64` before anybody can see its
/// digits. That's why a [`Value`] refuses such a decimal, even `1.5`, and why it refuses to write a number that no Rust
/// number stands for. If you'd rather have the nearest `f64` than an error, wrap the value in this type. It works in
/// both directions, and between two sides that are both jstrict, every digit still survives.
///
/// Use it for JSON that belongs to somebody else and that people read with other libraries too, such as the unknown
/// members of a type you publish.
///
/// ```
/// use jstrict::{Rounded, Value, json};
///
/// let text = r#"{"retry": 1.5, "id": 7}"#;
/// assert!(serde_json::from_str::<Value>(text).is_err());
///
/// let answer: Rounded<Value> = serde_json::from_str(text)?;
/// assert_eq!(answer.get(), &json!({"retry": 1.5, "id": 7}));
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// In a type of your own, `serde(with)` or a wrapper such as this one keeps it out of your API:
///
/// ```
/// use jstrict::{Object, Rounded};
/// use serde::{Deserialize, Deserializer};
///
/// #[derive(Deserialize)]
/// struct Problem {
///     title: String,
///     #[serde(default, deserialize_with = "rounded")]
///     details: Object,
/// }
///
/// fn rounded<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Object, D::Error> {
///     Rounded::deserialize(deserializer).map(Rounded::into_inner)
/// }
///
/// let problem: Problem = serde_json::from_str(r#"{"title": "Oops", "details": {"after": 2.5}}"#)?;
/// assert_eq!(problem.details.to_string(), r#"{"after":2.5}"#);
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// `serde_json` hands over the text of a number if its feature `arbitrary_precision` is on, and then every digit
/// survives. It does that with an object that has one member, `$serde_json::private::Number`. An object of the text
/// that looks the same is read as the number too, as `serde_json` itself does.
///
/// You can read and write a [`Value`], an [`Array`], an [`Object`] and a [`NumberBuf`] in it, and also write a
/// [`ValueRef`] and a `&Number`. A number past the range of an `f64` is an error
/// when it's written, because it has no nearest one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rounded<T> {
    /// The JSON.
    json: T,
}

impl<T> Rounded<T> {
    /// Wraps JSON that may be rounded.
    ///
    /// ```
    /// use jstrict::{Rounded, json};
    ///
    /// let long = json!([0.12345678901234567890]);
    /// assert!(serde_json::to_string(&long).is_err());
    /// assert_eq!(
    ///     serde_json::to_string(&Rounded::new(long))?,
    ///     "[0.12345678901234568]"
    /// );
    /// # Ok::<(), serde_json::Error>(())
    /// ```
    #[must_use]
    pub fn new(json: T) -> Rounded<T> {
        Rounded { json }
    }

    /// Returns the JSON.
    ///
    /// ```
    /// use jstrict::{Rounded, json};
    ///
    /// assert_eq!(Rounded::new(json!(1.5)).get(), &json!(1.5));
    /// ```
    #[must_use]
    pub fn get(&self) -> &T {
        &self.json
    }

    /// Takes the JSON out.
    ///
    /// ```
    /// use jstrict::{Rounded, json};
    ///
    /// assert_eq!(Rounded::new(json!(1.5)).into_inner(), json!(1.5));
    /// ```
    #[must_use]
    pub fn into_inner(self) -> T {
        self.json
    }
}

/// Reads a value from `deserializer`, which asks jstrict for its content by `name`.
fn read<'de, D: Deserializer<'de>>(name: &'static str, deserializer: D) -> Result<Value, D::Error> {
    deserialize::Part::whole(name, Decimals::Rounded).deserialize(deserializer)
}

/// Implements both directions for the types that own a value.
macro_rules! rounded_values {
    ($($name:ident)*) => {$(
        impl Serialize for Rounded<$name> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                Rounded::new(ValueRef::from(&self.json)).serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for Rounded<$name> {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Rounded<$name>, D::Error> {
                let value = read(json_text::NAME, deserializer)?;
                $name::try_from(value).map(Rounded::new).map_err(D::Error::custom)
            }
        }
    )*};
}

rounded_values!(Value Array Object);

impl Serialize for Rounded<ValueRef<'_>> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize::Part::new(self.json, Decimals::Rounded).serialize(serializer)
    }
}

impl Serialize for Rounded<&Number> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_number(self.json, Decimals::Rounded, serializer)
    }
}

impl Serialize for Rounded<NumberBuf> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_number(&self.json, Decimals::Rounded, serializer)
    }
}

impl<'de> Deserialize<'de> for Rounded<NumberBuf> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Rounded<NumberBuf>, D::Error> {
        let value = read(json_text::NUMBER_NAME, deserializer)?;
        NumberBuf::try_from(value).map(Rounded::new).map_err(D::Error::custom)
    }
}
