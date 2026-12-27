//! Values from Rust types.

use crate::{
    number::{NonFinite, Number, NumberBuf},
    value::{Array, Object, Str, Value},
};
use alloc::{
    borrow::{Cow, ToOwned},
    boxed::Box,
    string::String,
    vec::Vec,
};

/// `From` for the types that a variant is made from, each with the function that makes the payload.
macro_rules! from_payloads {
    ($($source:ty => $variant:ident with $payload:expr;)*) => {$(
        impl From<$source> for Value {
            fn from(source: $source) -> Value {
                Value::$variant($payload(source))
            }
        }
    )*};
}

from_payloads! {
    &str => String with Str::from;
    &String => String with Str::from;
    &Str => String with Str::from;
    String => String with Str::from;
    Box<str> => String with Str::from;
    Cow<'_, str> => String with Str::from;
    char => String with Str::from;
    &Number => Number with Number::to_owned;
    &NumberBuf => Number with NumberBuf::clone;
    i8 => Number with NumberBuf::from;
    i16 => Number with NumberBuf::from;
    i32 => Number with NumberBuf::from;
    i64 => Number with NumberBuf::from;
    i128 => Number with NumberBuf::from;
    isize => Number with NumberBuf::from;
    u8 => Number with NumberBuf::from;
    u16 => Number with NumberBuf::from;
    u32 => Number with NumberBuf::from;
    u64 => Number with NumberBuf::from;
    u128 => Number with NumberBuf::from;
    usize => Number with NumberBuf::from;
}

/// `From` for the payloads themselves.
macro_rules! from_variants {
    ($($payload:ty => $variant:ident;)*) => {$(
        impl From<$payload> for Value {
            fn from(payload: $payload) -> Value {
                Value::$variant(payload)
            }
        }
    )*};
}

from_variants! {
    bool => Bool;
    NumberBuf => Number;
    Str => String;
    Array => Array;
    Object => Object;
}

/// Makes an array and converts each item into a [`Value`].
///
/// `Vec::new()` alone doesn't say what the items are, so use `Array::new()` for an empty array. For items of different
/// types, use [`json!`](crate::json), or [`Array::from`] with a `Vec<Value>`, which moves the list as it is.
///
/// ```
/// use jstrict::Object;
///
/// let tags = vec!["indoor".to_owned(), "roof".to_owned()];
/// let mut sensor = Object::new();
/// sensor.insert("tags", tags);
/// assert_eq!(sensor.to_string(), r#"{"tags":["indoor","roof"]}"#);
/// ```
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Value {
        Value::Array(items.into_iter().collect())
    }
}

/// Copies the value, as `clone` does.
impl From<&Value> for Value {
    fn from(value: &Value) -> Value {
        value.clone()
    }
}

/// Copies the array.
impl From<&Array> for Value {
    fn from(array: &Array) -> Value {
        Value::Array(array.clone())
    }
}

/// Copies the object.
impl From<&Object> for Value {
    fn from(object: &Object) -> Value {
        Value::Object(object.clone())
    }
}

/// A finite float becomes a number with the text of [`NumberBuf`]: the shortest one that reads back as the same float.
/// That isn't always the exact value of the float. 2^60 becomes `1152921504606847000`.
impl TryFrom<f64> for Value {
    type Error = NonFinite;

    fn try_from(number: f64) -> Result<Value, NonFinite> {
        NumberBuf::try_from(number).map(Value::Number)
    }
}

/// A finite float becomes a number with the text of [`NumberBuf`]: the shortest one that reads back as the same float.
/// That isn't always the exact value of the float. 2^60 becomes `1152921500000000000`.
impl TryFrom<f32> for Value {
    type Error = NonFinite;

    fn try_from(number: f32) -> Result<Value, NonFinite> {
        NumberBuf::try_from(number).map(Value::Number)
    }
}
