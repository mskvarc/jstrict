//! A JSON value as the walk through it, so that values of different parsers can be compared.
//!
//! A list holds a value of any depth, and it is compared, printed and dropped without recursion.

use std::{collections::HashSet, ops::Range};

/// One step of the walk through a value, in the order of the source.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string, with its escapes decoded.
    String(String),
    /// The key of a member, with its escapes decoded. The events of its value follow.
    Key(String),
    /// The start of an array.
    StartArray,
    /// The end of the innermost array.
    EndArray,
    /// The start of an object.
    StartObject,
    /// The end of the innermost object.
    EndObject,
}

/// What a parser keeps of a number.
#[derive(Clone, Debug, PartialEq)]
pub enum Number {
    /// The text as written.
    Text(String),
    /// The text, with an exponent that always starts with `e+` or `e-`.
    Respelled(String),
    /// The value of an integer.
    Integer(i128),
    /// The nearest double.
    Float(f64),
}

/// What a parser read from a text.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// The walk through the value.
    pub events: Vec<Event>,
    /// The bytes of each value and each key, in the order in which they start. `None` for a parser that does
    /// not tell them.
    pub spans: Option<Vec<Range<usize>>>,
}

impl Event {
    /// Whether this event says the same as `exact`, whose number is the text as written, as far as this event's number
    /// tells.
    #[must_use]
    pub fn agrees_with(&self, exact: &Event) -> bool {
        match (self, exact) {
            (Event::Number(kept), Event::Number(Number::Text(text))) => kept.is_kept_from(text),
            _ => self == exact,
        }
    }
}

impl Number {
    /// Whether a parser that read `text` may have kept this.
    fn is_kept_from(&self, text: &str) -> bool {
        match self {
            Number::Text(kept) => kept == text,
            Number::Respelled(kept) => *kept == respelled(text),
            Number::Integer(kept) => text.parse() == Ok(*kept),
            Number::Float(kept) => text.parse() == Ok(*kept),
        }
    }
}

/// `text`, with an exponent that starts with `e+` or `e-`.
fn respelled(text: &str) -> String {
    match text.split_once(['e', 'E']) {
        None => text.to_owned(),
        Some((digits, exponent)) if exponent.starts_with(['+', '-']) => format!("{digits}e{exponent}"),
        Some((digits, exponent)) => format!("{digits}e+{exponent}"),
    }
}

/// The deepest nesting of arrays and objects in a value, which is 0 for a value without any.
#[must_use]
pub fn depth(events: &[Event]) -> usize {
    let mut open = 0_usize;
    let mut deepest = 0;
    for event in events {
        match event {
            Event::StartArray | Event::StartObject => {
                open += 1;
                deepest = deepest.max(open);
            }
            Event::EndArray | Event::EndObject => open -= 1,
            Event::Null | Event::Bool(_) | Event::Number(_) | Event::String(_) | Event::Key(_) => {}
        }
    }
    deepest
}

/// Whether `wanted` holds for the text of a number in a value. A number that was not kept as text is passed over.
#[must_use]
pub fn any_number(events: &[Event], wanted: fn(&str) -> bool) -> bool {
    events.iter().any(|event| matches!(event, Event::Number(Number::Text(text)) if wanted(text)))
}

/// Whether an object in a value has two members with the same key.
#[must_use]
pub fn repeats_a_key(events: &[Event]) -> bool {
    let mut open = Vec::new();
    events.iter().any(|event| match event {
        Event::StartObject => {
            open.push(HashSet::new());
            false
        }
        Event::EndObject => {
            open.pop();
            false
        }
        Event::Key(key) => open.last_mut().is_some_and(|keys| !keys.insert(key)),
        Event::Null | Event::Bool(_) | Event::Number(_) | Event::String(_) | Event::StartArray | Event::EndArray => false,
    })
}

#[cfg(test)]
mod tests;
