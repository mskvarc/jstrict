//! `serde_json` with number text, member order and any depth.
//!
//! The events come from its deserializer, because its `Value` keeps one of two members with the same key.

use std::fmt::{Formatter, Result as FormatResult};

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, from_slice, to_string, to_string_pretty};

use crate::{
    event::{Event, Number, Reading, repeats_a_key},
    layout::Layout,
    parsers::{Keeps, Parser},
};

/// The key under which `serde_json` hands over the text of a number, as the only member of a map.
const NUMBER: &str = "$serde_json::private::Number";

/// `serde_json` behind the interface.
pub const PARSER: Parser = Parser {
    name: "serde_json",
    read,
    fault: |_| None,
    write,
    keeps: Keeps::Value,
    departures: &[],
};

/// Reads a text.
///
/// It goes through a reader, which counts lines and columns as it goes. From a slice, an error in the innermost of many
/// levels counts them again for each level.
fn read(text: &[u8]) -> Option<Reading> {
    let mut parser = serde_json::Deserializer::from_reader(text);
    parser.disable_recursion_limit();
    let mut events = Vec::new();
    Recorder { events: &mut events }
        .deserialize(serde_stacker::Deserializer::new(&mut parser))
        .ok()?;
    parser.end().ok()?;
    Some(Reading { events, spans: None })
}

/// Writes the `Value` of a text of at most 127 levels, if a `Value` keeps everything that the text says.
fn write(text: &[u8], layout: Layout) -> Option<String> {
    let value: Value = from_slice(text).ok()?;
    if !is_kept_by_value(&read(text)?.events) {
        return None;
    }
    match layout {
        Layout::Compact => to_string(&value).ok(),
        Layout::Indented => to_string_pretty(&value).ok(),
    }
}

/// Whether a `Value` keeps a value whole. It loses all but one of the members with the same key, respells exponents,
/// and takes a member with the key [`NUMBER`] for a number.
fn is_kept_by_value(events: &[Event]) -> bool {
    let is_number_key = |event: &Event| matches!(event, Event::Key(key) if key == NUMBER);
    let has_exponent = |event: &Event| matches!(event, Event::Number(Number::Respelled(text)) if text.contains('e'));
    !repeats_a_key(events) && !events.iter().any(|event| is_number_key(event) || has_exponent(event))
}

/// Records one value from a deserializer.
struct Recorder<'a> {
    /// Where the events go.
    events: &'a mut Vec<Event>,
}

/// What the call of a visitor was about.
#[derive(PartialEq, Eq)]
enum Visited {
    /// A value of the text, which is recorded.
    Value,
    /// The text of a number, which has replaced the start of a map.
    NumberText,
}

impl Recorder<'_> {
    /// Records an event that ends a value.
    fn record(self, event: Event) -> Visited {
        self.events.push(event);
        Visited::Value
    }
}

impl<'de> DeserializeSeed<'de> for Recorder<'_> {
    type Value = Visited;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Visited, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Recorder<'_> {
    type Value = Visited;

    fn expecting(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        formatter.write_str("any JSON value")
    }

    fn visit_unit<E>(self) -> Result<Visited, E> {
        Ok(self.record(Event::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Visited, E> {
        Ok(self.record(Event::Bool(value)))
    }

    /// An integer of 64 bits arrives as its value. RFC 8259 has one spelling for each, apart from `-0`, which arrives as
    /// text.
    fn visit_u64<E>(self, value: u64) -> Result<Visited, E> {
        Ok(self.record(Event::Number(Number::Respelled(value.to_string()))))
    }

    /// Like [`Recorder::visit_u64`], for an integer below zero.
    fn visit_i64<E>(self, value: i64) -> Result<Visited, E> {
        Ok(self.record(Event::Number(Number::Respelled(value.to_string()))))
    }

    fn visit_str<E>(self, value: &str) -> Result<Visited, E> {
        Ok(self.record(Event::String(value.to_owned())))
    }

    /// Only the text of a number arrives as an owned string. A string of the text is borrowed from it, or from the
    /// buffer in which its escapes were decoded.
    fn visit_string<E: Error>(self, value: String) -> Result<Visited, E> {
        self.events.truncate(self.events.len().saturating_sub(2));
        self.events.push(Event::Number(Number::Respelled(value)));
        Ok(Visited::NumberText)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Visited, A::Error> {
        self.events.push(Event::StartArray);
        while items.next_element_seed(Recorder { events: self.events })?.is_some() {}
        Ok(self.record(Event::EndArray))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Visited, A::Error> {
        self.events.push(Event::StartObject);
        while let Some(key) = members.next_key::<String>()? {
            self.events.push(Event::Key(key));
            if members.next_value_seed(Recorder { events: self.events })? == Visited::NumberText {
                return Ok(Visited::Value);
            }
        }
        Ok(self.record(Event::EndObject))
    }
}
