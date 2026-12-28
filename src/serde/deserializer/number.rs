//! Picks the Rust number that a visitor gets for a JSON number.
//!
//! A type that asks for an integer gets one for every number that is an integer, however it's spelled. A type that asks
//! for a float wants the nearest one. Any other visitor gets a Rust number with exactly the same value. If there isn't
//! one, a buffer of serde gets the text and every other visitor gets an error.

use crate::{
    error::Error,
    message::ShownNumber,
    number::Number,
    serde::{
        buffer,
        plain_number::{Decimals, NoPlainNumber, PlainInteger},
    },
};
use alloc::{format, string::ToString};
use serde_core::de::{Error as _, Unexpected, Visitor};

/// Shows `number` to a visitor that accepts anything.
pub(in crate::serde) fn show<'de, V: Visitor<'de>>(number: &Number, decimals: Decimals, visitor: V) -> Result<V::Value, Error> {
    let is_buffer = buffer::is_buffer::<V::Value>();
    // A buffer can't hold 128-bit integers, and hardly a type that takes any number can.
    let has_large_integers = !is_buffer && decimals == Decimals::Exact;
    let integer = PlainInteger::of(number).filter(|integer| has_large_integers || integer.has_64_bits());
    if let Some(integer) = integer {
        return show_plain_integer(integer, visitor);
    }
    match (number.to_f64(), decimals) {
        (Some(float), _) => visitor.visit_f64(float),
        (None, Decimals::Rounded) => show_as_f64(number, visitor),
        (None, Decimals::Exact) if is_buffer => buffer::show_text(number, visitor),
        (None, Decimals::Exact) => Err(refused(&NoPlainNumber(number).to_string(), &visitor)),
    }
}

/// Shows an integer to a visitor.
pub(in crate::serde) fn show_plain_integer<'de, V: Visitor<'de>>(integer: PlainInteger, visitor: V) -> Result<V::Value, Error> {
    match integer {
        PlainInteger::U64(integer) => visitor.visit_u64(integer),
        PlainInteger::I64(integer) => visitor.visit_i64(integer),
        PlainInteger::U128(integer) => visitor.visit_u128(integer),
        PlainInteger::I128(integer) => visitor.visit_i128(integer),
    }
}

/// Shows `number` to the visitor of an integer type. The visitor itself checks whether the integer is in its range.
pub(in crate::serde) fn show_as_integer<'de, V: Visitor<'de>>(number: &Number, visitor: V) -> Result<V::Value, Error> {
    if let Some(integer) = PlainInteger::of_short(number) {
        return show_plain_integer(integer, visitor);
    }
    let small = number.to_u64().map(PlainInteger::U64).or_else(|| number.to_i64().map(PlainInteger::I64));
    let integer = small
        .or_else(|| number.to_u128().map(PlainInteger::U128))
        .or_else(|| number.to_i128().map(PlainInteger::I128));
    match integer {
        Some(integer) => show_plain_integer(integer, visitor),
        None => show(number, Decimals::Exact, visitor),
    }
}

/// Shows the `f64` nearest to `number` to the visitor of an `f64`.
pub(in crate::serde) fn show_as_f64<'de, V: Visitor<'de>>(number: &Number, visitor: V) -> Result<V::Value, Error> {
    match number.to_f64_rounded() {
        Some(float) => visitor.visit_f64(float),
        None => Err(past_the_range(number, &visitor)),
    }
}

/// Shows the `f32` nearest to `number` to the visitor of an `f32`. Rounding to an `f64` first could end up at the float
/// next to it.
pub(in crate::serde) fn show_as_f32<'de, V: Visitor<'de>>(number: &Number, visitor: V) -> Result<V::Value, Error> {
    match number.to_f32_rounded() {
        Some(float) => visitor.visit_f32(float),
        None => Err(past_the_range(number, &visitor)),
    }
}

/// Returns the error for a number past the range of the float type, which has no nearest float.
fn past_the_range<'de>(number: &Number, visitor: &impl Visitor<'de>) -> Error {
    refused(
        &format!("the number {}, which is past the range of the type", ShownNumber(number.as_str())),
        visitor,
    )
}

/// Returns the error for a number, with `what` as its description and what `visitor` wanted instead.
fn refused<'de>(what: &str, visitor: &impl Visitor<'de>) -> Error {
    Error::invalid_value(Unexpected::Other(what), visitor)
}
