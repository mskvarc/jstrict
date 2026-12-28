//! The loop that writes a value.
//!
//! It goes through the value once and doesn't recurse, so no value is too deep for it. The containers around the one
//! that's being written wait in a [`Stack`].

use crate::{
    value::Value,
    value_ref::{Target, ValueRef, View},
    write::{
        buffer::{Buffer, ROOM},
        compact_source::CompactSource,
        escape::write_quoted,
        format::{Format, Layout},
        nodes::Numbered,
        representation::{Open, Representation},
        stack::Stack,
        whitespace::{Nothing, Whitespace},
    },
};
use alloc::string::String;
use core::{fmt, mem};

/// Writes `value` in the layout of `format`. A value without parts doesn't need a buffer.
pub(super) fn write(value: ValueRef<'_>, format: &Format, out: &mut dyn fmt::Write) -> fmt::Result {
    match value.view() {
        View::Null => out.write_str("null"),
        View::Bool(true) => out.write_str("true"),
        View::Bool(false) => out.write_str("false"),
        View::Number(number) => out.write_str(number.as_str()),
        View::String(string) => write_quoted(string, out),
        View::Array(_) | View::Object(_) => match value.target() {
            Target::Value(value) => write_source(value, format, out),
            Target::Array(array) => write_container(Open::<&Value>::Array(array.iter()), format, out),
            Target::Object(object) => write_container(Open::<&Value>::Object(object.members()), format, out),
            Target::Node(node) => {
                let is_compact = format.layout() == Layout::Compact;
                match is_compact.then(|| CompactSource::of(node)).flatten() {
                    Some(source) => source.write(out),
                    None => write_source(Numbered::new(node), format, out),
                }
            }
        },
    }
}

/// Returns `value` as text in the layout of `format`.
pub(super) fn to_text(value: ValueRef<'_>, format: &Format) -> String {
    let mut text = String::with_capacity(least_length(value));
    match write(value, format, &mut text) {
        Ok(()) => text,
        // A `String` takes any text.
        Err(fmt::Error) => String::new(),
    }
}

/// Guesses how long the text of a container is at least, so that the room for it doesn't have to grow many times. Returns 0 if
/// it's short, because then it comes in one piece and gets the room that it needs.
fn least_length(value: ValueRef<'_>) -> usize {
    // A value takes up to four times as many bytes as its compact text.
    let of_size = |size: Option<usize>| size.map(|size| size / 4).filter(|&length| length > ROOM).unwrap_or_default();
    match value.target() {
        Target::Value(Value::Array(array)) | Target::Array(array) => of_size(array.size()),
        Target::Value(Value::Object(object)) | Target::Object(object) => of_size(object.size()),
        // If a document is compact, its text comes in a few large pieces, and otherwise nobody knows how much shorter it gets.
        Target::Node(_) | Target::Value(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => 0,
    }
}

/// Writes an array or an object in the layout of `format`.
fn write_source<'a>(value: impl Representation<'a>, format: &Format, out: &mut dyn fmt::Write) -> fmt::Result {
    write_container(value.container().ok_or(fmt::Error)?, format, out)
}

/// Writes `container` in the layout of `format`.
fn write_container<'a, S: Representation<'a>>(container: Open<'a, S>, format: &Format, out: &mut dyn fmt::Write) -> fmt::Result {
    match format.layout() {
        Layout::Compact => write_with(container, Nothing, out),
        Layout::Indented(lines) => write_with(container, lines, out),
    }
}

/// Writes `container` with `whitespace` between its tokens.
fn write_with<'a, S: Representation<'a>>(container: Open<'a, S>, whitespace: impl Whitespace, out: &mut dyn fmt::Write) -> fmt::Result {
    let mut room = [0; ROOM];
    let mut buffer = Buffer::new(&mut room);
    let mut around = Stack::new();
    let mut innermost = container;
    // What comes before the next item or key: the bracket of its container, or a comma.
    let mut before = innermost.opening();
    loop {
        let level = around.len() + 1;
        // Continues to the next container, or to the end of this one.
        let inner = match &mut innermost {
            Open::Array(items) => loop {
                let Some(item) = items.next() else { break None };
                buffer = buffer.with_room(out)?;
                buffer = whitespace.line(buffer, out, before, level)?;
                before = b',';
                if let Some(inner) = item.container() {
                    break Some(inner);
                }
                buffer = item.add(buffer, out)?;
            },
            Open::Object(members) => loop {
                let Some((key, member)) = members.next() else { break None };
                buffer = buffer.with_room(out)?;
                buffer = whitespace.member::<S>(buffer, out, before, level, key)?;
                before = b',';
                if let Some(inner) = member.container() {
                    break Some(inner);
                }
                buffer = member.add(buffer, out)?;
            },
        };
        if let Some(inner) = inner {
            before = inner.opening();
            around.push(mem::replace(&mut innermost, inner));
            continue;
        }
        buffer = if before == b',' {
            whitespace.close(buffer, out, innermost.closing(), level - 1)?
        } else {
            buffer.ascii(out, [before, innermost.closing()])?
        };
        before = b',';
        match around.pop() {
            Some(container) => innermost = container,
            None => return buffer.finish(out),
        }
    }
}
