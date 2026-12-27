//! sonic-rs, whose `Value` keeps every member in its order, and the value of a number.

use sonic_rs::{JsonNumberTrait, Value, ValueRef, from_slice};

use crate::{
    difference::{Departure, Explained},
    event::{Event, Number, Reading, any_number, depth},
    parsers::{Keeps, Parser},
};

/// sonic-rs behind the interface.
pub const PARSER: Parser = Parser {
    name: "sonic-rs",
    read,
    fault: |_| None,
    write: |_, _| None,
    keeps: Keeps::Value,
    departures: &DEPARTURES,
};

/// Where sonic-rs differs from the reference.
const DEPARTURES: [Departure; 4] = [
    Departure {
        reason: "refuses a number past the range of a double, a limit that RFC 8259 section 6 allows",
        example: || "[1e400]".to_owned(),
        explains: Explained::Refuses(|events| any_number(events, |text| text.parse().is_ok_and(f64::is_infinite))),
    },
    Departure {
        reason: "refuses more than 254 levels, a limit that RFC 8259 section 9 allows",
        example: || "[".repeat(255) + &"]".repeat(255),
        explains: Explained::Refuses(|events| depth(events) > 254),
    },
    Departure {
        reason: "cuts a long exponent after four digits, so a number with many digits seems to be past the range of a double",
        example: || format!("1{}e-12345", "0".repeat(1_800)),
        explains: Explained::Refuses(|events| any_number(events, has_a_long_exponent)),
    },
    Departure {
        reason: "cuts a long exponent after four digits, so a number with many digits has another value",
        example: || format!("1{}e-10000", "0".repeat(1_000)),
        explains: Explained::ReadsNumber(has_a_long_exponent),
    },
];

/// Whether the exponent of a number has more than four digits, without those zeros that change nothing.
fn has_a_long_exponent(text: &str) -> bool {
    let exponent = text.split_once(['e', 'E']).map_or("", |(_, exponent)| exponent);
    exponent.trim_start_matches(['+', '-']).trim_start_matches('0').len() > 4
}

/// The stack that sonic-rs needs for as many levels as it reads. Without optimisation it is more than the 2 MiB that a
/// thread has.
const NEEDED: usize = if cfg!(debug_assertions) { 8 * 1024 * 1024 } else { 512 * 1024 };

/// Reads a text.
fn read(text: &[u8]) -> Option<Reading> {
    let value = stacker::maybe_grow(NEEDED, 2 * NEEDED, || from_slice(text)).ok()?;
    let mut events = Vec::new();
    record(&value, &mut events)?;
    Some(Reading { events, spans: None })
}

/// Records a value. It recurses, because sonic-rs reads at most 254 levels.
fn record(value: &Value, events: &mut Vec<Event>) -> Option<()> {
    match value.as_ref() {
        ValueRef::Null => events.push(Event::Null),
        ValueRef::Bool(value) => events.push(Event::Bool(value)),
        ValueRef::Number(number) => {
            let integer = number.as_i64().map(i128::from).or_else(|| number.as_u64().map(i128::from));
            events.push(Event::Number(integer.map(Number::Integer).or_else(|| number.as_f64().map(Number::Float))?));
        }
        ValueRef::String(string) => events.push(Event::String(string.to_owned())),
        ValueRef::Array(items) => {
            events.push(Event::StartArray);
            for item in items {
                record(item, events)?;
            }
            events.push(Event::EndArray);
        }
        ValueRef::Object(members) => {
            events.push(Event::StartObject);
            for (key, value) in members {
                events.push(Event::Key(key.to_owned()));
                record(value, events)?;
            }
            events.push(Event::EndObject);
        }
    }
    Some(())
}
