//! The two texts that a writer of JSON gives for a value, built from its events.
//!
//! RFC 8259 leaves the escapes of a string to the writer, and RFC 8785 section 3.2.2.2 fixes them: the short form where
//! there is one, `\u` with lower case digits for the other control characters, and nothing else.

use std::iter::repeat_n;

use crate::event::{Event, Number};

/// The deepest value whose indented text is asked for. That text grows with the depth of every line.
pub const INDENTED_DEPTH: usize = 128;

/// How a value is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// No whitespace.
    Compact,
    /// Two spaces for each level, and one item or member on each line. An empty array or object stays on its line.
    Indented,
}

/// The text of a value, or `None` if a number of it was kept as a value and not as text.
#[must_use]
pub fn write(events: &[Event], layout: Layout) -> Option<String> {
    let mut text = String::new();
    let mut level = 0_usize;
    let mut before = None;
    for event in events {
        if matches!(event, Event::EndArray | Event::EndObject) {
            level -= 1;
        }
        push_separator(&mut text, before, event, layout, level);
        match event {
            Event::Null => text.push_str("null"),
            Event::Bool(true) => text.push_str("true"),
            Event::Bool(false) => text.push_str("false"),
            Event::Number(Number::Text(number) | Number::Respelled(number)) => text.push_str(number),
            Event::Number(Number::Integer(_) | Number::Float(_)) => return None,
            Event::String(string) | Event::Key(string) => push_string(&mut text, string),
            Event::StartArray => text.push('['),
            Event::EndArray => text.push(']'),
            Event::StartObject => text.push('{'),
            Event::EndObject => text.push('}'),
        }
        if matches!(event, Event::StartArray | Event::StartObject) {
            level += 1;
        }
        before = Some(event);
    }
    Some(text)
}

/// Appends what stands between two events that follow each other.
fn push_separator(text: &mut String, before: Option<&Event>, event: &Event, layout: Layout, level: usize) {
    let starts = matches!(before, Some(Event::StartArray | Event::StartObject));
    let ends = matches!(event, Event::EndArray | Event::EndObject);
    match before {
        None => return,
        Some(Event::Key(_)) => {
            text.push_str(if layout == Layout::Indented { ": " } else { ":" });
            return;
        }
        Some(_) if starts && ends => return,
        Some(_) if starts || ends => {}
        Some(_) => text.push(','),
    }
    if layout == Layout::Indented {
        text.push('\n');
        text.extend(repeat_n("  ", level));
    }
}

/// Appends a string with its quotes and escapes.
pub(crate) fn push_string(text: &mut String, string: &str) {
    text.push('"');
    for character in string.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\u{8}' => text.push_str("\\b"),
            '\t' => text.push_str("\\t"),
            '\n' => text.push_str("\\n"),
            '\u{c}' => text.push_str("\\f"),
            '\r' => text.push_str("\\r"),
            '\0'..='\u{1f}' => text.extend(format!("\\u{:04x}", u32::from(character)).chars()),
            _ => text.push(character),
        }
    }
    text.push('"');
}

#[cfg(test)]
mod tests;
