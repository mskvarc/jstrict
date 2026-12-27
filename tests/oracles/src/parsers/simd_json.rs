//! simd-json, whose tape keeps every member in its order, and the value of a number.

use simd_json::{Node, StaticNode, to_tape};

use crate::{
    difference::{Departure, Explained},
    event::{Event, Number, Reading, any_number, depth},
    parsers::{Keeps, Parser},
};

/// simd-json behind the interface.
pub const PARSER: Parser = Parser {
    name: "simd-json",
    read,
    fault: |_| None,
    write: |_, _| None,
    keeps: Keeps::Value,
    departures: &DEPARTURES,
};

/// Where simd-json differs from the reference.
const DEPARTURES: [Departure; 3] = [
    Departure {
        reason: "refuses a number past the range of a double, a limit that RFC 8259 section 6 allows",
        example: || "[1e400]".to_owned(),
        explains: Explained::Refuses(|events| any_number(events, |text| text.parse().is_ok_and(f64::is_infinite))),
    },
    Departure {
        reason: "refuses an integer of more than 64 bits, a limit that RFC 8259 section 6 allows",
        example: || "[-9223372036854775809, 18446744073709551616]".to_owned(),
        explains: Explained::Refuses(|events| any_number(events, is_past_64_bits)),
    },
    Departure {
        reason: "refuses more than 1,024 levels, a limit that RFC 8259 section 9 allows",
        example: || "[".repeat(1025) + &"]".repeat(1025),
        explains: Explained::Refuses(|events| depth(events) > 1024),
    },
];

/// Whether a number is written as an integer that neither an `i64` nor a `u64` holds.
fn is_past_64_bits(text: &str) -> bool {
    !text.contains(['.', 'e', 'E']) && text.parse::<i64>().is_err() && text.parse::<u64>().is_err()
}

/// An array or object of the tape whose nodes are still being read.
struct Open {
    /// What ends it.
    end: Event,
    /// The keys, items and values that are still to come.
    left: usize,
}

/// Reads a text.
fn read(text: &[u8]) -> Option<Reading> {
    // It decodes strings in place.
    let mut text = text.to_vec();
    let tape = to_tape(&mut text).ok()?;
    let mut events = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    for node in tape.0 {
        let is_key = open.last().is_some_and(|open| open.end == Event::EndObject && open.left % 2 == 0);
        if let Some(open) = open.last_mut() {
            open.left -= 1;
        }
        match node {
            Node::Static(value) => events.push(scalar(value)),
            Node::String(string) if is_key => events.push(Event::Key(string.to_owned())),
            Node::String(string) => events.push(Event::String(string.to_owned())),
            Node::Array { len, .. } => {
                events.push(Event::StartArray);
                open.push(Open {
                    end: Event::EndArray,
                    left: len,
                });
            }
            Node::Object { len, .. } => {
                events.push(Event::StartObject);
                open.push(Open {
                    end: Event::EndObject,
                    left: 2 * len,
                });
            }
        }
        while let Some(done) = open.pop_if(|open| open.left == 0) {
            events.push(done.end);
        }
    }
    Some(Reading { events, spans: None })
}

/// The event of a value without items.
fn scalar(value: StaticNode) -> Event {
    match value {
        StaticNode::Null => Event::Null,
        StaticNode::Bool(value) => Event::Bool(value),
        StaticNode::I64(value) => Event::Number(Number::Integer(value.into())),
        StaticNode::U64(value) => Event::Number(Number::Integer(value.into())),
        StaticNode::F64(value) => Event::Number(Number::Float(value)),
    }
}
