//! Reads the crate's types from any format.
//!
//! From jstrict, a number or a container arrives as its text, so every digit survives and no value is too deep. Another
//! format hands over the parts one by one, and numbers that it has already read into Rust types.
//!
//! A text format that reads a decimal into an `f64` may have rounded it, and you can't tell from the `f64`. So a value
//! refuses decimals from such a format. In a binary format the `f64` is exactly what the document holds, so a value
//! accepts it. An attribute like `flatten` keeps what it has read in a buffer of serde, which looks like one more text
//! format. jstrict only puts exact numbers in there, or a mark that carries the text of a number, so a value accepts
//! both from it.

use crate::{
    number::{NonFinite, NumberBuf},
    serde::{
        buffer,
        capacity::capacity,
        depth::Depth,
        json_text,
        plain_number::Decimals,
        recognition::{Peer, is_own_error},
    },
    value::{Array, Object, Str, Value},
};
use alloc::string::String;
use core::fmt;
use serde_core::{
    Deserialize,
    Deserializer,
    de::{DeserializeSeed, Error, MapAccess, SeqAccess, Unexpected, Visitor},
};

/// The start of the key in the maps that `serde_json` hands over instead of a number. With its `arbitrary_precision`
/// feature it does this for every number except 64-bit integers. Such a map looks exactly like an object that has the
/// same key.
const MAPS_OF_SERDE_JSON: &str = "$serde_json::private::";

/// The key of such a map for a number, whose text is the value.
const NUMBER_OF_SERDE_JSON: &str = "$serde_json::private::Number";

/// The error for a number that may differ from the one in the document.
const MAY_BE_ROUNDED: &str = "a number that another text format has read may be rounded, so read the JSON text with jstrict or ask for a `Rounded`";

/// The error for an object with such a key, where rounded numbers are fine.
const KEY_OF_SERDE_JSON: &str = "an object has a key that starts with `$serde_json::private::`, which `serde_json` keeps for itself";

/// The start of the key in the map that toml hands over instead of a date.
const DATE_OF_TOML: &str = "$__toml_private_";

/// The error for a null key, which JSON doesn't have.
const NULL_KEY: &str = "a key of an object is null";

/// The error for a TOML date.
const NO_DATE: &str = "a date of TOML is no JSON value, so read it into a type that has a date";

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
        Part::whole(json_text::NAME, Decimals::Exact).deserialize(deserializer)
    }
}

/// A value that hasn't been read yet.
pub(super) struct Part {
    /// How many containers are around it.
    depth: Depth,
    /// The name that tells jstrict what to hand over.
    name: &'static str,
    /// Whether another text format may have rounded a decimal.
    decimals: Decimals,
}

impl Part {
    /// A whole value that asks jstrict for its content by `name`.
    pub(super) const fn whole(name: &'static str, decimals: Decimals) -> Part {
        Part {
            depth: Depth::of_a_value(),
            name,
            decimals,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Part {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        let peer = Peer::of(|| deserializer.is_human_readable());
        let visitor = PartVisitor {
            depth: self.depth,
            decimals: self.decimals,
            peer,
        };
        match peer {
            Peer::Jstrict => deserializer.deserialize_newtype_struct(self.name, visitor),
            Peer::Text | Peer::Binary => deserializer.deserialize_any(visitor),
        }
    }
}

/// Makes a value out of what a format shows it.
struct PartVisitor {
    /// How many containers are around the value.
    depth: Depth,
    /// Whether another text format may have rounded a decimal.
    decimals: Decimals,
    /// Where the value comes from.
    peer: Peer,
}

impl PartVisitor {
    /// Whether the content was read by another text format. `E` is the error type it came with.
    fn is_from_another_text<E: Error>(&self) -> bool {
        self.peer == Peer::Text && !is_own_error::<E>(E::custom)
    }

    /// Returns the value for a float, or an error if another text format may have rounded it.
    fn float<E: Error>(&self, number: Result<Value, NonFinite>) -> Result<Value, E> {
        if self.decimals == Decimals::Exact && self.is_from_another_text::<E>() {
            return Err(E::custom(MAY_BE_ROUNDED));
        }
        number.map_err(E::custom)
    }

    /// Returns the visitor for what is inside an option or a newtype struct at this depth.
    fn wrapped<E: Error>(self) -> Result<PartVisitor, E> {
        let depth = self.depth.wrapped().map_err(E::custom)?;
        Ok(PartVisitor { depth, ..self })
    }

    /// Returns a function that makes the [`Part`] for each item or member of a container at this depth.
    fn parts<E: Error>(&self) -> Result<impl Fn() -> Part, E> {
        let depth = self.depth.deeper().map_err(E::custom)?;
        let decimals = self.decimals;
        Ok(move || Part {
            depth,
            name: json_text::NAME,
            decimals,
        })
    }
}

/// The visitor methods for types that convert into a value with `From`.
macro_rules! visit_values {
    ($($method:ident $type:ty;)*) => {$(
        fn $method<E: Error>(self, value: $type) -> Result<Value, E> {
            Ok(Value::from(value))
        }
    )*};
}

impl<'de> Visitor<'de> for PartVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    visit_values! {
        visit_bool bool;
        visit_i64 i64;
        visit_i128 i128;
        visit_u64 u64;
        visit_u128 u128;
        visit_str &str;
        visit_string String;
    }

    fn visit_f32<E: Error>(self, float: f32) -> Result<Value, E> {
        self.float(Value::try_from(float))
    }

    fn visit_f64<E: Error>(self, float: f64) -> Result<Value, E> {
        self.float(Value::try_from(float))
    }

    /// Reads the JSON text of the value, which only jstrict hands over. In another format the bytes are data, and JSON
    /// has no bytes.
    fn visit_bytes<E: Error>(self, bytes: &[u8]) -> Result<Value, E> {
        match self.peer {
            Peer::Jstrict => json_text::parse(bytes).map_err(|error| E::custom(format_args!("{error:#}"))),
            Peer::Text | Peer::Binary => Err(E::invalid_type(Unexpected::Bytes(bytes), &self)),
        }
    }

    fn visit_none<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self.wrapped()?)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self.wrapped()?)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let part = self.parts()?;
        let mut array = Array::with_capacity(capacity(items.size_hint()));
        while let Some(item) = items.next_element_seed(part())? {
            array.push(item);
        }
        Ok(array.into())
    }

    /// In a buffer that jstrict has filled, a map whose first key is null represents a number.
    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Value, A::Error> {
        let is_from_jstrict = is_own_error::<A::Error>(A::Error::custom);
        // Some formats can't read a plain key as an option. A null key never means a number in those, so they are asked
        // for a string.
        let next_key = |members: &mut A| {
            if is_from_jstrict {
                members.next_key::<Option<Str>>()
            } else {
                members.next_key::<Str>().map(|key| key.map(Some))
            }
        };
        let mut next = next_key(&mut members)?;
        if next == Some(None) {
            // The number doesn't count as a level.
            let text = buffer::read_text(&mut members)?.ok_or_else(|| A::Error::custom(NULL_KEY))?;
            return text.parse::<NumberBuf>().map(Value::from).map_err(A::Error::custom);
        }
        let asks_to_round = self.decimals == Decimals::Rounded && self.is_from_another_text::<A::Error>();
        if asks_to_round && matches!(&next, Some(Some(key)) if *key == NUMBER_OF_SERDE_JSON) {
            // The number doesn't count as a level. An object can only pass for one if it has nothing else in it.
            let text: String = members.next_value()?;
            let number = text.parse::<NumberBuf>().map_err(|_| A::Error::custom(KEY_OF_SERDE_JSON))?;
            let is_alone = next_key(&mut members)?.is_none();
            return is_alone.then(|| number.into()).ok_or_else(|| A::Error::custom(KEY_OF_SERDE_JSON));
        }
        let part = self.parts()?;
        let mut object = Object::with_capacity(capacity(members.size_hint()));
        while let Some(key) = next {
            let key = key.ok_or_else(|| A::Error::custom(NULL_KEY))?;
            if key.starts_with('$') && self.is_from_another_text::<A::Error>() {
                refuse_private(&key, self.decimals).map_err(A::Error::custom)?;
            }
            object.push(key, members.next_value_seed(part())?);
            next = next_key(&mut members)?;
        }
        Ok(object.into())
    }
}

/// Fails if `key` belongs to a map that another crate hands over for something that isn't an object.
fn refuse_private(key: &str, decimals: Decimals) -> Result<(), &'static str> {
    if key.starts_with(MAPS_OF_SERDE_JSON) {
        Err(match decimals {
            Decimals::Exact => MAY_BE_ROUNDED,
            Decimals::Rounded => KEY_OF_SERDE_JSON,
        })
    } else if key.starts_with(DATE_OF_TOML) {
        Err(NO_DATE)
    } else {
        Ok(())
    }
}

impl<'de> Deserialize<'de> for NumberBuf {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<NumberBuf, D::Error> {
        let value = Part::whole(json_text::NUMBER_NAME, Decimals::Exact).deserialize(deserializer)?;
        NumberBuf::try_from(value).map_err(D::Error::custom)
    }
}

impl<'de> Deserialize<'de> for Str {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Str, D::Error> {
        String::deserialize(deserializer).map(Str::from)
    }
}

/// Implements `Deserialize` for the containers by reading a [`Value`] first.
macro_rules! deserialize_containers {
    ($($name:ident)*) => {$(
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<$name, D::Error> {
                $name::try_from(Value::deserialize(deserializer)?).map_err(D::Error::custom)
            }
        }
    )*};
}

deserialize_containers!(Array Object);

#[cfg(test)]
mod tests {
    use crate::{
        document::Document,
        number::NumberBuf,
        serde::from_value,
        value::{Object, Value},
    };
    use alloc::string::ToString;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Flat {
        #[serde(flatten)]
        rest: Object,
    }

    /// This runs without the feature `std` too, which nothing here may need.
    #[test]
    fn a_decimal_from_jstrict_passes_a_buffer_of_serde() {
        let flat: Flat = from_value(&Document::parse(r#"{"a":2.5,"b":[-0]}"#).unwrap()).unwrap();
        assert_eq!(flat.rest.to_string(), r#"{"a":2.5,"b":[-0]}"#);
    }

    // `serde_json` counts the lines of an error with `memchr`, which aligns its reads by the address. Miri takes that for a
    // mistake under `-Zmiri-symbolic-alignment-check`.
    #[test]
    #[cfg_attr(miri, ignore = "memchr does not pass the symbolic check of alignment")]
    fn a_decimal_from_another_text_format_is_refused() {
        assert!(serde_json::from_str::<Value>("2.5").is_err());
        assert!(serde_json::from_str::<Flat>(r#"{"a":2.5}"#).is_err());
        assert_eq!(serde_json::from_str::<NumberBuf>("25").unwrap().as_str(), "25");
    }
}
