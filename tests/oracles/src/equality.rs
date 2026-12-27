//! The equality of RFC 6902 section 4.6 and JSON Schema 2020-12 core section 4.2.2, from their words.
//!
//! Every value falls into a class, and two values are equal exactly when they are in the same one. The class of an array
//! is the list of the classes of its items, and that of an object the sorted list of its members. So members with the
//! same key match one to one, which neither standard decides.

use std::collections::HashMap;

use num_bigint::BigInt;

use crate::{
    event::{Event, Number},
    reference::read,
};

/// Whether two values are equal, or `None` if a number of one was kept as a value and not as text.
#[must_use]
pub fn equal(left: &[Event], right: &[Event]) -> Option<bool> {
    let mut classes = Classes::default();
    Some(classes.of_value(left)? == classes.of_value(right)?)
}

/// Whether two texts hold equal values, or `None` if one of them is no JSON.
#[must_use]
pub fn equal_texts(left: &[u8], right: &[u8]) -> Option<bool> {
    equal(&read(left).ok()?.events, &read(right).ok()?.events)
}

/// What makes values equal, with the items of an array or object replaced by their classes.
#[derive(PartialEq, Eq, Hash)]
enum Form<'a> {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// Any spelling of one number.
    Number(Decimal),
    /// A string.
    String(&'a str),
    /// The classes of the items, in order.
    Array(Vec<usize>),
    /// The keys and the classes of the members, sorted.
    Object(Vec<(&'a str, usize)>),
}

/// The value `digits * 10^exponent`, where `digits` neither starts nor ends with a zero and is empty for zero.
#[derive(PartialEq, Eq, Hash)]
struct Decimal {
    /// Whether the number is below zero.
    negative: bool,
    /// The significant digits.
    digits: String,
    /// The power of ten. It is zero for zero.
    exponent: BigInt,
}

/// The classes seen so far.
#[derive(Default)]
struct Classes<'a>(HashMap<Form<'a>, usize>);

impl<'a> Classes<'a> {
    /// The class of a form, which is a new one the first time.
    fn of_form(&mut self, form: Form<'a>) -> usize {
        let next = self.0.len();
        *self.0.entry(form).or_insert(next)
    }

    /// The class of a value.
    fn of_value(&mut self, events: &'a [Event]) -> Option<usize> {
        let mut open: Vec<Form<'a>> = Vec::new();
        let mut keys = Vec::new();
        let mut class = None;
        for event in events {
            let form = match event {
                Event::Null => Form::Null,
                Event::Bool(value) => Form::Bool(*value),
                Event::Number(Number::Text(text) | Number::Respelled(text)) => Form::Number(Decimal::read(text)?),
                Event::Number(Number::Integer(_) | Number::Float(_)) => return None,
                Event::String(string) => Form::String(string),
                Event::Key(key) => {
                    keys.push(key.as_str());
                    continue;
                }
                Event::StartArray => {
                    open.push(Form::Array(Vec::new()));
                    continue;
                }
                Event::StartObject => {
                    open.push(Form::Object(Vec::new()));
                    continue;
                }
                Event::EndArray | Event::EndObject => {
                    let mut form = open.pop()?;
                    if let Form::Object(members) = &mut form {
                        members.sort_unstable();
                    }
                    form
                }
            };
            let done = self.of_form(form);
            match open.last_mut() {
                Some(Form::Array(items)) => items.push(done),
                Some(Form::Object(members)) => members.push((keys.pop()?, done)),
                Some(Form::Null | Form::Bool(_) | Form::Number(_) | Form::String(_)) | None => class = Some(done),
            }
        }
        class
    }
}

impl Decimal {
    /// The value of a number of RFC 8259 section 6.
    fn read(text: &str) -> Option<Decimal> {
        let (negative, unsigned) = text.strip_prefix('-').map_or((false, text), |unsigned| (true, unsigned));
        let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{whole}{fraction}");
        let trimmed = digits.trim_end_matches('0');
        if trimmed.is_empty() {
            return Some(Decimal {
                negative: false,
                digits: String::new(),
                exponent: BigInt::ZERO,
            });
        }
        let exponent: BigInt = exponent.parse().ok()?;
        let exponent = exponent - fraction.len() + (digits.len() - trimmed.len());
        Some(Decimal {
            negative,
            digits: trimmed.trim_start_matches('0').to_owned(),
            exponent,
        })
    }
}

#[cfg(test)]
mod tests;
