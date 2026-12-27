//! What [`json!`](crate::json) calls when it expands. Nothing here is part of the API, and any release can change it.

use crate::{
    document::Document,
    number::{Number, NumberBuf},
    value::{Array, Object, Str, Value},
    value_ref::{ArrayRef, ObjectRef, ValueRef},
};
use alloc::{borrow::Cow, boxed::Box, string::String, vec::Vec};

/// A Rust literal in [`json!`](crate::json).
///
/// The inherent methods handle literals that don't name their type. So `5` is an `i128` here and can have more than 32
/// bits, and `1.50` keeps its text. Every other literal goes through [`OtherLiteral`].
///
/// The compiler also looks for the method among the traits in the caller's scope, so it has a name that no trait is
/// likely to use.
#[derive(Debug)]
pub struct Literal<T>(pub T);

impl Literal<i128> {
    /// Returns the integer that `text` spells in Rust. `-0` keeps its sign, as it does in a JSON text.
    #[must_use]
    pub fn into_json_literal(self, text: &str) -> Value {
        if self.0 == 0 && is_negated(text) {
            return Value::Number(NumberBuf::from_text("-0"));
        }
        self.0.into()
    }
}

impl Literal<f64> {
    /// Returns the number that `text` spells in Rust, with every digit.
    #[must_use]
    pub fn into_json_literal(self, text: &str) -> Value {
        Value::Number(NumberBuf::from_text(&json_number(text)))
    }
}

/// Returns the JSON number with the digits of a Rust float literal.
///
/// A literal may have `_` between its digits, the suffix `f64`, leading zeros, and no digit after its point. RFC 8259
/// section 6 allows none of these.
fn json_number(literal: &str) -> String {
    let literal: String = literal.chars().filter(|character| *character != '_').collect();
    let unsigned = literal.trim_start_matches('-');
    let sign = if is_negated(&literal) { "-" } else { "" };
    let digits = unsigned.trim_end_matches("f64").trim_end_matches('.').trim_start_matches('0');
    let zero = if digits.starts_with(|first: char| first.is_ascii_digit()) { "" } else { "0" };
    [sign, zero, digits].concat()
}

/// Whether a literal has a leading minus that counts. A macro that negates a literal which already has a minus writes
/// two, and they cancel out.
fn is_negated(literal: &str) -> bool {
    literal.starts_with('-') && !literal.starts_with("--")
}

/// A literal whose type is known, like `"a"` or `5_u8`.
pub trait OtherLiteral {
    /// The type of the literal.
    type Itself;

    /// Returns the literal itself, which was written as `text`. Whether it can become a JSON value is up to [`value`],
    /// whose error message says what to do.
    fn into_json_literal(self, text: &str) -> Self::Itself;
}

impl<T> OtherLiteral for Literal<T> {
    type Itself = T;

    fn into_json_literal(self, _text: &str) -> T {
        self.0
    }
}

/// What an expression in [`json!`](crate::json) can be: everything that has a `From` into [`Value`], an `Option` of
/// that, and a reference to a list. A type that the crate itself has a `From` for can also be behind one reference,
/// which is what an iterator over a list yields, or behind two, which is what it yields for a list of references.
///
/// The references and the `Option` are handled here and not with `From`, because another `From` for [`Value`] can break
/// type inference in the caller's code. The trait also exists for the message that the compiler shows for any other
/// type.
#[diagnostic::on_unimplemented(
    message = "a `{Self}` does not turn into a JSON value",
    label = "this needs `From<{Self}>` for `jstrict::Value`",
    note = "a float can be NaN, so write `Value::try_from(float)?`",
    note = "a list is `&list`, or `&list[..]` if it has a fixed length, and a map is `map.into_iter().collect::<jstrict::Object>()`",
    note = "a type with `Serialize` is `jstrict::to_value(&it)?`, with the feature `serde`",
    note = "a value behind more than two references is `*it`"
)]
pub trait JsonValue {
    /// Converts the expression.
    fn into_value(self) -> Value;
}

/// The bound isn't `T: Into<Value>`, because then the compiler couldn't rule out that an `Option` satisfies it, and
/// `Option` has an impl of its own.
#[diagnostic::do_not_recommend]
impl<T> JsonValue for T
where
    Value: From<T>,
{
    fn into_value(self) -> Value {
        Value::from(self)
    }
}

/// `None` becomes `null`.
#[diagnostic::do_not_recommend]
impl<T: JsonValue> JsonValue for Option<T> {
    fn into_value(self) -> Value {
        self.map_or(Value::Null, JsonValue::into_value)
    }
}

/// The contents of the `Option` are copied, like anything else behind a reference.
#[diagnostic::do_not_recommend]
impl<'a, T> JsonValue for &'a Option<T>
where
    &'a T: JsonValue,
{
    fn into_value(self) -> Value {
        self.as_ref().into_value()
    }
}

/// Each item is copied, like anything else behind a reference.
///
/// A `Vec` that isn't behind a reference converts through its `From`, which moves the items. A reference to an array of
/// a fixed length isn't accepted, because the literal `b"abc"` is one, and nobody means three numbers by that.
#[diagnostic::do_not_recommend]
impl<'a, T> JsonValue for &'a [T]
where
    &'a T: JsonValue,
{
    fn into_value(self) -> Value {
        Value::Array(self.iter().map(JsonValue::into_value).collect())
    }
}

/// Works like a slice of the whole `Vec`.
#[diagnostic::do_not_recommend]
impl<'a, T> JsonValue for &'a Vec<T>
where
    &'a T: JsonValue,
{
    fn into_value(self) -> Value {
        self.as_slice().into_value()
    }
}

/// Implements [`JsonValue`] for references to types that are `Copy`.
macro_rules! references_are_values {
    ($($name:ty)*) => {$(
        #[diagnostic::do_not_recommend]
        impl JsonValue for &$name {
            fn into_value(self) -> Value {
                Value::from(*self)
            }
        }
    )*};
}

references_are_values!(bool char i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize ArrayRef<'_> ObjectRef<'_> ValueRef<'_>);

/// Implements [`JsonValue`] for references to types that own text, where the reference itself has no `From` into
/// [`Value`].
macro_rules! references_are_strings {
    ($($name:ty)*) => {$(
        #[diagnostic::do_not_recommend]
        impl JsonValue for &$name {
            fn into_value(self) -> Value {
                Value::from(&**self)
            }
        }
    )*};
}

references_are_strings!(Box<str> Cow<'_, str>);

/// Implements [`JsonValue`] for a reference to a reference, which is what the items of `&list` are if the list holds
/// references. The brackets before a type have its parameter, if it has one.
///
/// There's a separate impl for each type. A single one for all of them would overlap with the `From` that a caller can
/// write for a reference to a reference to their own type.
macro_rules! references_to_references_are_values {
    ($([$($item:ident)?] $name:ty;)*) => {$(
        #[diagnostic::do_not_recommend]
        impl<'a $(, $item)?> JsonValue for &&'a $name
        $(where
            &'a $item: JsonValue,)?
        {
            fn into_value(self) -> Value {
                (*self).into_value()
            }
        }
    )*};
}

references_to_references_are_values! {
    [] bool; [] char; [] str; [] &str;
    [] i8; [] i16; [] i32; [] i64; [] i128; [] isize; [] u8; [] u16; [] u32; [] u64; [] u128; [] usize;
    [] String; [] Box<str>; [] Cow<'_, str>; [] Str;
    [] Number; [] NumberBuf; [] Array; [] Object; [] Value; [] Document;
    [] ArrayRef<'_>; [] ObjectRef<'_>; [] ValueRef<'_>;
    [T] Option<T>; [T] Vec<T>; [T] [T];
}

/// Converts an expression to a value. The expression is an argument here, so that an error about its type points at it.
#[must_use]
pub fn value(expression: impl JsonValue) -> Value {
    expression.into_value()
}

/// Creates the array that the items are pushed to.
#[must_use]
pub fn array() -> Array {
    Array::new()
}

/// Creates the object that the members are pushed to.
#[must_use]
pub fn object() -> Object {
    Object::new()
}

#[cfg(test)]
mod tests {
    use crate::__private::json_number;

    #[test]
    fn a_float_literal_keeps_its_digits_and_loses_what_json_does_not_have() {
        for (literal, number) in [
            ("1.50", "1.50"),
            ("-1.50", "-1.50"),
            ("--1.5", "1.5"),
            ("0.10", "0.10"),
            ("3.141592653589793238462643383279", "3.141592653589793238462643383279"),
            ("00.5", "0.5"),
            ("01.5", "1.5"),
            ("0.0", "0.0"),
            ("-0.0", "-0.0"),
            ("2.", "2"),
            ("0.", "0"),
            ("100.", "100"),
            ("1_000.000_1", "1000.0001"),
            ("1e3", "1e3"),
            ("0e3", "0e3"),
            ("0_1E-0_3", "1E-03"),
            ("1.5e+3f64", "1.5e+3"),
            ("7f64", "7"),
            ("0_f64", "0"),
            ("-1.5_f64", "-1.5"),
        ] {
            assert_eq!(json_number(literal), number, "{literal}");
        }
    }
}
