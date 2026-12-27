//! The canonical form of RFC 8785, from its words.
//!
//! Section 3.2.3 sorts the members of every object by the UTF-16 code units of their keys. Section 3.2.2.2 has the
//! escapes of strings, which are those of [`layout`](mod@crate::layout), and section 3.2.2.3 the text of a double, which
//! is that of [`float_text`].

use std::ops::Range;

use crate::{
    event::{Event, Number},
    float_text,
    layout::push_string,
};

/// What is still to be written.
enum Rest {
    /// This character.
    Character(char),
    /// The key at this place.
    Key(usize),
    /// The value whose events start at this place.
    Value(usize),
}

/// The canonical text of a value. `None` if it has none, because an object has a duplicate key or a number is past the
/// range of a double.
#[must_use]
pub fn canonical(events: &[Event]) -> Option<String> {
    let ends = ends(events);
    let mut text = String::new();
    let mut rest = vec![Rest::Value(0)];
    while let Some(next) = rest.pop() {
        match next {
            Rest::Character(character) => text.push(character),
            Rest::Key(place) => push_string(&mut text, key(events, place)?),
            Rest::Value(place) => match events.get(place)? {
                Event::Null => text.push_str("null"),
                Event::Bool(value) => text.push_str(&value.to_string()),
                Event::Number(Number::Text(number) | Number::Respelled(number)) => text.push_str(&float_text::double(number.parse().ok()?)?),
                Event::Number(Number::Integer(_) | Number::Float(_)) | Event::Key(_) | Event::EndArray | Event::EndObject => return None,
                Event::String(string) => push_string(&mut text, string),
                Event::StartArray => {
                    text.push('[');
                    rest.push(Rest::Character(']'));
                    let items = values(place + 1..*ends.get(place)?, &ends);
                    for (number, item) in items.into_iter().enumerate().rev() {
                        rest.push(Rest::Value(item));
                        if number > 0 {
                            rest.push(Rest::Character(','));
                        }
                    }
                }
                Event::StartObject => {
                    text.push('{');
                    rest.push(Rest::Character('}'));
                    // Every key counts as a value of its own here.
                    let parts = values(place + 1..*ends.get(place)?, &ends);
                    let mut members: Vec<_> = parts.into_iter().step_by(2).map(|key| (utf_16(events, key), key)).collect();
                    members.sort();
                    if members.windows(2).any(|pair| matches!(pair, [(first, _), (second, _)] if first == second)) {
                        return None;
                    }
                    for (number, (_, key)) in members.into_iter().enumerate().rev() {
                        rest.extend([Rest::Value(key + 1), Rest::Character(':'), Rest::Key(key)]);
                        if number > 0 {
                            rest.push(Rest::Character(','));
                        }
                    }
                }
            },
        }
    }
    Some(text)
}

/// The key at `place`.
fn key(events: &[Event], place: usize) -> Option<&str> {
    match events.get(place)? {
        Event::Key(key) => Some(key),
        Event::Null | Event::Bool(_) | Event::Number(_) | Event::String(_) | Event::StartArray | Event::EndArray | Event::StartObject | Event::EndObject => {
            None
        }
    }
}

/// The UTF-16 code units of the key at `place`.
fn utf_16(events: &[Event], place: usize) -> Vec<u16> {
    key(events, place).unwrap_or_default().encode_utf16().collect()
}

/// For each event the place of the last one of its value.
fn ends(events: &[Event]) -> Vec<usize> {
    let mut ends: Vec<_> = (0..events.len()).collect();
    let mut open = Vec::new();
    for (place, event) in events.iter().enumerate() {
        match event {
            Event::StartArray | Event::StartObject => open.push(place),
            Event::EndArray | Event::EndObject => {
                if let Some(end) = open.pop().and_then(|start: usize| ends.get_mut(start)) {
                    *end = place;
                }
            }
            Event::Null | Event::Bool(_) | Event::Number(_) | Event::String(_) | Event::Key(_) => {}
        }
    }
    ends
}

/// The places at which the values in `inside` start, and the keys too.
fn values(inside: Range<usize>, ends: &[usize]) -> Vec<usize> {
    let mut places = Vec::new();
    let mut place = inside.start;
    while place < inside.end {
        places.push(place);
        place = ends.get(place).map_or(inside.end, |end| end + 1);
    }
    places
}

#[cfg(test)]
mod tests;
