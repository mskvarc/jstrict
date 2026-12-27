//! Converts a reference or a value into a Rust type, or says why it can't. The reason can also come from the caller.
//!
//! `list` has the `Vec` of an array, and `map` the maps of an object.

mod list;
mod map;

use crate::{
    kind::Kind,
    number::{Number, NumberBuf},
    shape_error::ShapeError,
    value::{Array, Object, Str, Value},
    value_ref::{ArrayRef, ObjectRef, ValueRef},
};
use alloc::{
    borrow::{Cow, ToOwned},
    string::{String, ToString},
};
use core::fmt;

impl ShapeError {
    /// Makes an error that says that `value` breaks one of your own rules. It has the location of the value if that is
    /// part of a [`Document`](crate::Document).
    ///
    /// The message is shown as it is, before the location. So say what's wrong and leave out where. It can end up in a
    /// log, so don't put the contents of a string in it if they could be secret.
    ///
    /// ```
    /// use jstrict::{Document, ShapeError, ValueRef};
    ///
    /// fn quantity(order: ValueRef<'_>) -> Result<u32, ShapeError> {
    ///     match order.read_required("quantity")? {
    ///         0 => {
    ///             let quantity = order.get_required("quantity")?;
    ///             Err(ShapeError::custom(quantity, "a quantity is at least 1"))
    ///         }
    ///         quantity => Ok(quantity),
    ///     }
    /// }
    ///
    /// let order = Document::parse(r#"{"quantity": 0}"#)?;
    /// if let Err(error) = quantity(order.root()) {
    ///     assert_eq!(
    ///         error.to_string(),
    ///         "a quantity is at least 1 at line 1, column 14"
    ///     );
    ///     assert_eq!(format!("{error:#}"), "a quantity is at least 1");
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn custom<'a>(value: impl Into<ValueRef<'a>>, message: impl fmt::Display) -> ShapeError {
        ShapeError::broken_rule(message.to_string().into(), value.into().location())
    }
}

impl ValueRef<'_> {
    /// The error that the value isn't of the kind `expected`.
    fn is_not(self, expected: Kind) -> ShapeError {
        ShapeError::wrong_kind(expected, self.kind(), self.location())
    }
}

/// `TryFrom` a reference for the types that borrow, each with the function that reads it.
macro_rules! borrows {
    ($($target:ty, $kind:ident, $read:expr;)*) => {$(
        impl<'a> TryFrom<ValueRef<'a>> for $target {
            type Error = ShapeError;

            fn try_from(value: ValueRef<'a>) -> Result<$target, ShapeError> {
                $read(value).ok_or_else(|| value.is_not(Kind::$kind))
            }
        }

        impl<'a> TryFrom<&'a Value> for $target {
            type Error = ShapeError;

            fn try_from(value: &'a Value) -> Result<$target, ShapeError> {
                ValueRef::from(value).try_into()
            }
        }
    )*};
}

borrows! {
    &'a str, String, ValueRef::as_str;
    Cow<'a, str>, String, |value: ValueRef<'a>| value.as_str().map(Cow::Borrowed);
    &'a Number, Number, ValueRef::as_number;
    ArrayRef<'a>, Array, ValueRef::as_array;
    ObjectRef<'a>, Object, ValueRef::as_object;
}

/// `TryFrom` a reference and a value for the types that own their data, each with the function that reads it.
macro_rules! owns {
    ($($target:ty, $read:expr;)*) => {$(
        impl TryFrom<ValueRef<'_>> for $target {
            type Error = ShapeError;

            fn try_from(value: ValueRef<'_>) -> Result<$target, ShapeError> {
                $read(value)
            }
        }

        impl TryFrom<&Value> for $target {
            type Error = ShapeError;

            fn try_from(value: &Value) -> Result<$target, ShapeError> {
                ValueRef::from(value).try_into()
            }
        }
    )*};
}

owns! {
    bool, |value: ValueRef<'_>| value.as_bool().ok_or_else(|| value.is_not(Kind::Bool));
    String, |value| <&str>::try_from(value).map(String::from);
    Str, |value| <&str>::try_from(value).map(Str::from);
    NumberBuf, |value| <&Number>::try_from(value).map(Number::to_owned);
    Array, |value| ArrayRef::try_from(value).map(Value::from)?.try_into();
    Object, |value| ObjectRef::try_from(value).map(Value::from)?.try_into();
}

/// `TryFrom` a number, a reference and a value for the number types, each with the function that reads it, and with
/// docs where there's something to say.
macro_rules! numbers {
    ($($(#[$documentation:meta])* $target:ident, $read:expr;)*) => {$(
        $(#[$documentation])*
        impl TryFrom<&Number> for $target {
            type Error = ShapeError;

            fn try_from(number: &Number) -> Result<$target, ShapeError> {
                $read(number).ok_or_else(|| ShapeError::unrepresentable_number(number, stringify!($target), None))
            }
        }

        /// Same as from a `&Number`, for a field that owns its number.
        impl TryFrom<&NumberBuf> for $target {
            type Error = ShapeError;

            fn try_from(number: &NumberBuf) -> Result<$target, ShapeError> {
                <$target>::try_from(&**number)
            }
        }

        /// Same as from a `&Number`. This drops the number, so pass `&number` if you still need it.
        impl TryFrom<NumberBuf> for $target {
            type Error = ShapeError;

            fn try_from(number: NumberBuf) -> Result<$target, ShapeError> {
                <$target>::try_from(&*number)
            }
        }

        $(#[$documentation])*
        impl TryFrom<ValueRef<'_>> for $target {
            type Error = ShapeError;

            fn try_from(value: ValueRef<'_>) -> Result<$target, ShapeError> {
                let number = value.as_number().ok_or_else(|| value.is_not(Kind::Number))?;
                $read(number).ok_or_else(|| ShapeError::unrepresentable_number(number, stringify!($target), value.location()))
            }
        }

        impl TryFrom<&Value> for $target {
            type Error = ShapeError;

            fn try_from(value: &Value) -> Result<$target, ShapeError> {
                ValueRef::from(value).try_into()
            }
        }
    )*};
}

numbers! {
    i8, |number: &Number| number.to_i64()?.try_into().ok();
    i16, |number: &Number| number.to_i64()?.try_into().ok();
    i32, |number: &Number| number.to_i64()?.try_into().ok();
    i64, Number::to_i64;
    i128, Number::to_i128;
    isize, |number: &Number| number.to_i64()?.try_into().ok();
    u8, |number: &Number| number.to_u64()?.try_into().ok();
    u16, |number: &Number| number.to_u64()?.try_into().ok();
    u32, |number: &Number| number.to_u64()?.try_into().ok();
    u64, Number::to_u64;
    u128, Number::to_u128;
    usize, |number: &Number| number.to_u64()?.try_into().ok();
    /// Rounds to the nearest float, as [`Number::to_f64_rounded`] does. A number past the range of the type is an
    /// error. By naming the type you ask for that. [`Number::to_f64`] tells you whether the float loses a digit.
    f64, Number::to_f64_rounded;
    /// Rounds to the nearest float, as [`Number::to_f32_rounded`] does. A number past the range of the type is an
    /// error. By naming the type you ask for that. [`Number::to_f32`] tells you whether the float loses a digit.
    f32, Number::to_f32_rounded;
}

/// `null` becomes `None`, and every other value `Some` of the type.
///
/// That's how a list can have gaps. `read_required` of an `Option` asks for a member that has to exist but can be
/// `null`. For most fields you want [`read_optional`](ValueRef::read_optional), which also returns `None` if the member
/// is missing.
///
/// You can't get an `Option<ValueRef>` this way, because std wraps every reference in a `Some`, even one to `null`.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{"hours": [21, null, 19]}"#)?;
/// let hours: Vec<Option<u8>> = doc.read_required("hours")?;
/// assert_eq!(hours, [Some(21), None, Some(19)]);
/// # Ok::<(), jstrict::Error>(())
/// ```
impl<'a, T> TryFrom<ValueRef<'a>> for Option<T>
where
    T: TryFrom<ValueRef<'a>>,
    T::Error: From<ShapeError>,
{
    type Error = T::Error;

    fn try_from(value: ValueRef<'a>) -> Result<Option<T>, T::Error> {
        if value.is_null() { Ok(None) } else { T::try_from(value).map(Some) }
    }
}

/// Same as from a [`ValueRef`].
impl<'a, T> TryFrom<&'a Value> for Option<T>
where
    T: TryFrom<ValueRef<'a>>,
    T::Error: From<ShapeError>,
{
    type Error = T::Error;

    fn try_from(value: &'a Value) -> Result<Option<T>, T::Error> {
        ValueRef::from(value).try_into()
    }
}

/// `null` becomes `None`, and every other value `Some` with a copy of it.
///
/// Use it with `read_required` for a member that has to exist and can be any JSON.
///
/// ```
/// use jstrict::{Document, Value, json};
///
/// let doc = Document::parse(r#"{"before": null, "after": [1.50]}"#)?;
/// let before: Option<Value> = doc.read_required("before")?;
/// let after: Option<Value> = doc.read_required("after")?;
/// assert_eq!((before, after), (None, Some(json!([1.50]))));
/// # Ok::<(), jstrict::Error>(())
/// ```
impl TryFrom<ValueRef<'_>> for Option<Value> {
    type Error = ShapeError;

    fn try_from(value: ValueRef<'_>) -> Result<Option<Value>, ShapeError> {
        Ok((!value.is_null()).then(|| value.to_value()))
    }
}

/// Same as from a [`ValueRef`].
impl TryFrom<&Value> for Option<Value> {
    type Error = ShapeError;

    fn try_from(value: &Value) -> Result<Option<Value>, ShapeError> {
        ValueRef::from(value).try_into()
    }
}

/// `TryFrom` a `&Value` and a `&mut Value` for the containers themselves, which a document doesn't have.
macro_rules! containers {
    ($($target:ident, $read:ident, $change:ident;)*) => {$(
        impl<'a> TryFrom<&'a Value> for &'a $target {
            type Error = ShapeError;

            fn try_from(value: &'a Value) -> Result<&'a $target, ShapeError> {
                value.$read().ok_or_else(|| ValueRef::from(value).is_not(Kind::$target))
            }
        }

        impl<'a> TryFrom<&'a mut Value> for &'a mut $target {
            type Error = ShapeError;

            fn try_from(value: &'a mut Value) -> Result<&'a mut $target, ShapeError> {
                let found = value.kind();
                value.$change().ok_or_else(|| ShapeError::wrong_kind(Kind::$target, found, None))
            }
        }
    )*};
}

containers! {
    Array, as_array, as_array_mut;
    Object, as_object, as_object_mut;
}

/// `TryFrom` a value for what's inside it.
macro_rules! payloads {
    ($($target:ty, $variant:ident;)*) => {$(
        /// Moves the contents out. A value of another kind is dropped. To keep it, use `TryFrom<&Value>`.
        impl TryFrom<Value> for $target {
            type Error = ShapeError;

            fn try_from(value: Value) -> Result<$target, ShapeError> {
                match value {
                    Value::$variant(payload) => Ok(payload.into()),
                    other => Err(ValueRef::from(&other).is_not(Kind::$variant)),
                }
            }
        }
    )*};
}

payloads! {
    NumberBuf, Number;
    Str, String;
    String, String;
    Array, Array;
    Object, Object;
}

/// `TryFrom` a value for the types that are copied out instead of moved.
macro_rules! scalars {
    ($($target:ty)*) => {$(
        impl TryFrom<Value> for $target {
            type Error = ShapeError;

            fn try_from(value: Value) -> Result<$target, ShapeError> {
                ValueRef::from(&value).try_into()
            }
        }
    )*};
}

scalars!(bool i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f64 f32);

#[cfg(test)]
mod tests {
    use crate::{
        document::Document,
        kind::Kind,
        number::{Number, NumberBuf},
        shape_error::{ShapeError, ShapeErrorKind},
        value::{Array, Object, Str, Value},
        value_ref::{ArrayRef, ObjectRef, ValueRef},
    };
    use alloc::{
        borrow::Cow,
        format,
        string::{String, ToString},
        vec::Vec,
    };

    /// The kinds that the error names.
    fn kinds(error: &ShapeError) -> Option<(Kind, Kind)> {
        Some((error.expected()?, error.found()?))
    }

    #[test]
    fn a_value_turns_into_the_type_of_its_kind() {
        let text = Value::from("a");
        assert_eq!(<&str>::try_from(&text), Ok("a"));
        assert_eq!(String::try_from(ValueRef::from(&text)).as_deref(), Ok("a"));
        assert!(Str::try_from(text).is_ok_and(|text| text == "a"));
        assert_eq!(bool::try_from(Value::from(true)), Ok(true));
        assert!(NumberBuf::try_from(Value::from(7)).is_ok_and(|number| number.as_str() == "7"));
        assert!(Array::try_from(Value::from(Array::new())).is_ok());
        assert!(<&Object>::try_from(&Value::from(Object::new())).is_ok());
    }

    #[test]
    fn another_kind_is_an_error_that_names_both() {
        let null = Value::Null;
        assert_eq!(<&str>::try_from(&null).err().as_ref().and_then(kinds), Some((Kind::String, Kind::Null)));
        assert_eq!(u8::try_from(&null).err().as_ref().and_then(kinds), Some((Kind::Number, Kind::Null)));
        assert_eq!(bool::try_from(&null).err().as_ref().and_then(kinds), Some((Kind::Bool, Kind::Null)));
        assert_eq!(ArrayRef::try_from(&null).err().as_ref().and_then(kinds), Some((Kind::Array, Kind::Null)));
        assert_eq!(ObjectRef::try_from(&null).err().as_ref().and_then(kinds), Some((Kind::Object, Kind::Null)));
        assert_eq!(Object::try_from(null).err().as_ref().and_then(kinds), Some((Kind::Object, Kind::Null)));
    }

    #[test]
    fn a_rule_of_the_program_is_an_error_with_its_words_and_the_location() {
        let document = Document::parse("[\n  -5]").unwrap();
        let item = document.root().as_array().unwrap().iter().next().unwrap();
        let error = ShapeError::custom(item, format_args!("{item} is below zero"));
        assert_eq!((error.kind(), error.location()), (ShapeErrorKind::Custom, item.location()));
        assert_eq!((error.key(), error.expected(), error.found()), (None, None, None));
        assert!(error.number().is_none() && error.first_key_location().is_none());
        assert_eq!(error.to_string(), "-5 is below zero at line 2, column 3");
        assert_eq!(format!("{error:#}"), "-5 is below zero");
        assert_eq!(ShapeError::custom(&Value::Null, "no").to_string(), "no");
    }

    #[test]
    fn a_container_is_copied_out_of_a_reference() {
        let document = Document::parse(r#"[{"b":1.50,"a":[],"b":null}]"#).unwrap();
        let array = Array::try_from(document.root()).unwrap();
        assert!(ValueRef::from(&array).is_identical(&document));
        let object = Object::try_from(&array[0]).unwrap();
        assert!(ValueRef::from(&object).is_identical(&array[0]));
        let item = document.root().as_array().unwrap().iter().next().unwrap();
        assert_eq!(Object::try_from(item), Ok(object));
        let error = Array::try_from(item).unwrap_err();
        assert_eq!((kinds(&error), error.location()), (Some((Kind::Array, Kind::Object)), item.location()));
        assert_eq!(Object::try_from(&Value::Null).err().as_ref().and_then(kinds), Some((Kind::Object, Kind::Null)));
    }

    #[test]
    fn a_text_that_may_be_borrowed_is_borrowed() {
        let document = Document::parse(r#"["a\n",7]"#).unwrap();
        let items: Vec<ValueRef<'_>> = document.root().try_into().unwrap();
        assert!(matches!(Cow::try_from(items[0]), Ok(Cow::Borrowed("a\n"))));
        assert_eq!(Cow::try_from(items[1]).err().as_ref().and_then(kinds), Some((Kind::String, Kind::Number)));
    }

    #[test]
    fn null_is_none_and_nothing_else_is() {
        let document = Document::parse(r#"[7,null,"a",300]"#).unwrap();
        let items: Vec<ValueRef<'_>> = document.root().try_into().unwrap();
        assert_eq!(Option::<u8>::try_from(items[0]), Ok(Some(7)));
        assert_eq!(Option::<u8>::try_from(items[1]), Ok(None));
        assert_eq!(Option::<u8>::try_from(items[2]), u8::try_from(items[2]).map(Some));
        let error = Option::<u8>::try_from(items[3]).unwrap_err();
        assert_eq!((error.kind(), error.location()), (ShapeErrorKind::UnrepresentableNumber, items[3].location()));
        assert_eq!(Option::<&str>::try_from(&Value::Null), Ok(None));
        assert_eq!(Option::<&str>::try_from(&Value::from("a")), Ok(Some("a")));
    }

    #[test]
    fn an_optional_value_is_a_copy_of_any_json_but_null() {
        let document = Document::parse(r#"[null,{"a":1.50},false]"#).unwrap();
        let items: Vec<Option<Value>> = document.root().try_into().unwrap();
        assert_eq!(items[0], None);
        assert_eq!(items[1].as_ref().map(ToString::to_string).as_deref(), Some(r#"{"a":1.50}"#));
        assert_eq!(items[2], Some(Value::from(false)));
        assert_eq!(Option::<Value>::try_from(&Value::Null), Ok(None));
        assert_eq!(Option::<Value>::try_from(&Value::from("a")), Ok(Some(Value::from("a"))));
    }

    #[test]
    fn a_container_to_change_is_the_one_of_the_value() {
        let mut value = Value::from(Array::new());
        assert!(<&mut Array>::try_from(&mut value).is_ok_and(|array| {
            array.push(1);
            array.len() == 1
        }));
        assert_eq!(value.as_array().map(|array| array.len()), Some(1));
        assert_eq!(
            <&mut Object>::try_from(&mut value).err().as_ref().and_then(kinds),
            Some((Kind::Object, Kind::Array))
        );
    }

    #[test]
    fn a_number_that_the_type_does_not_have_is_an_error_with_the_number() {
        let error = u8::try_from(&Value::from(-1)).err();
        assert_eq!(error.as_ref().map(ShapeError::kind), Some(ShapeErrorKind::UnrepresentableNumber));
        assert_eq!(error.as_ref().and_then(ShapeError::number).map(Number::as_str), Some("-1"));
        let number = NumberBuf::from(300);
        assert_eq!((u8::try_from(&number), u16::try_from(&number)), (u8::try_from(&*number), Ok(300)));
    }

    /// The `f32` nearest to 2^24 + 1 is 2^24, and the largest `f64` is below 1.8e308.
    #[test]
    fn a_type_of_float_gets_the_nearest_one_or_an_error_past_its_range() {
        let document = Document::parse("[-65.613616999999977, 16777217, 1.8e308]").unwrap();
        let items: Vec<ValueRef<'_>> = document.root().try_into().unwrap();
        assert_eq!(f64::try_from(items[0]), Ok(-65.613_616_999_999_98));
        assert_eq!(f32::try_from(items[1]), Ok(16_777_216.0));
        let error = f64::try_from(items[2]).unwrap_err();
        assert_eq!((error.kind(), error.location()), (ShapeErrorKind::UnrepresentableNumber, items[2].location()));
        assert_eq!(format!("{error:#}"), "expected a number that fits f64, found 1.8e308");
    }
}
