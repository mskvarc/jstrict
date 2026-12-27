//! Implements `==` between a value and a plain Rust type.
//!
//! Text can be on either side, but a `bool` or an integer only on the right. An impl for `i32` with a [`Value`] on the
//! right would be the second one that `i32` has. Then a line like `count == text.parse()?`, which has nothing to do
//! with JSON, would need a type annotation. Text can already be compared with several types, so it doesn't have that
//! problem.
//!
//! Floats have no impl. The decimal `0.1` and the float that's written the same way are two different numbers, so `==`
//! would have to ignore a difference that it catches everywhere else.

use crate::{number::Number, value::Value, value_ref::ValueRef};
use alloc::string::String;

/// Implements `==` with text on either side. It's true for a string with the same characters.
macro_rules! compares_with_text {
    ($($json:ty: $($text:ty)*;)*) => {$($(
        impl PartialEq<$text> for $json {
            fn eq(&self, other: &$text) -> bool {
                let other: &str = other.as_ref();
                self.as_str() == Some(other)
            }
        }

        impl PartialEq<$json> for $text {
            fn eq(&self, other: &$json) -> bool {
                other == self
            }
        }
    )*)*};
}

compares_with_text! {
    Value: str &str String &String;
    &Value: str String;
    ValueRef<'_>: str &str String &String;
    &ValueRef<'_>: str String;
}

/// Implements `==` with a `bool`. It's true for that literal.
macro_rules! compares_with_a_bool {
    ($($json:ty)*) => {$(
        impl PartialEq<bool> for $json {
            fn eq(&self, other: &bool) -> bool {
                self.as_bool() == Some(*other)
            }
        }
    )*};
}

compares_with_a_bool!(Value &Value ValueRef<'_> &ValueRef<'_>);

/// Implements `==` with an integer. It's true for a number with the same value, however it's spelled. Each row starts
/// with the method that reads the widest of its types.
macro_rules! compares_with_an_integer {
    ($($read:ident: $($integer:ident)*;)*) => {$($(
        impl PartialEq<$integer> for Value {
            fn eq(&self, other: &$integer) -> bool {
                ValueRef::from(self) == *other
            }
        }

        impl PartialEq<$integer> for &Value {
            fn eq(&self, other: &$integer) -> bool {
                ValueRef::from(*self) == *other
            }
        }

        impl PartialEq<$integer> for ValueRef<'_> {
            fn eq(&self, other: &$integer) -> bool {
                self.as_number().and_then(Number::$read).is_some_and(|number| $integer::try_from(number) == Ok(*other))
            }
        }

        impl PartialEq<$integer> for &ValueRef<'_> {
            fn eq(&self, other: &$integer) -> bool {
                **self == *other
            }
        }
    )*)*};
}

compares_with_an_integer! {
    to_i64: i8 i16 i32 i64 isize;
    to_u64: u8 u16 u32 u64 usize;
    to_i128: i128;
    to_u128: u128;
}
