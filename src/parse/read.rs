//! Turns bytes into a document or a value, or into the error for their first fault.
//!
//! UTF-8 is checked first and for the whole text, because that's fast, and the parser core then only has to deal with
//! ASCII. When a text is refused, everything that can be wrong with it is put in the order of the text, and the first
//! fault becomes the error.
//!
//! A text is first read as if it had no fault, which `faultless` does in one go. Only if that fails, it's read again
//! step by step, and this time each step keeps what the error needs.

use crate::{
    document::{Document, LargeObject, Node, ROOT, Table, TableBuilder},
    location::Location,
    memory::{self, NoMemory},
    parse::{
        ParseError,
        ParseErrorKind,
        WHITESPACE,
        build::{Limited, ValuesLeft},
        duplicates::{self, Duplicate},
        fault::{Fault, FaultKind},
        faultless::{self, CheckText, Input},
        limits::Limits,
        padded::{Padded, StackRoom, Utf8},
        parser,
    },
    scan::{at_best_level, baseline},
    value::Value,
    value_ref::value_of_nodes,
};
use alloc::{string::String, vec::Vec};
use simdutf8::basic;

/// The nodes of a text, and the numbers of the objects among them that need an index.
type Nodes = (Table, Vec<u32>);

/// Reads a JSON text into a document, which gets a copy of the text.
#[inline]
pub(super) fn read_document(bytes: &[u8], limits: Limits) -> Result<Document, ParseError> {
    match faultless::document(Input::Bytes(bytes), limits) {
        Some(document) => Ok(document),
        None => read_document_by_steps(copy_checked(bytes, limits)?, limits),
    }
}

/// Reads a JSON text into a document, which keeps the buffer of the text.
pub(super) fn read_document_owned(bytes: Vec<u8>, limits: Limits) -> Result<Document, ParseError> {
    let text = Padded::new(into_text(bytes, limits)?).map_err(|NoMemory| no_memory_for_text(limits))?;
    let mut buffer = Some(text);
    match faultless::document(Input::Owned(&mut buffer), limits) {
        Some(document) => Ok(document),
        // The buffer is still there, because only a document takes it.
        None => read_document_by_steps(buffer.ok_or_else(|| no_memory_for_text(limits))?, limits),
    }
}

/// Reads a JSON text into a document step by step. Each step keeps what the error needs.
#[cold]
#[inline(never)]
fn read_document_by_steps(text: Padded, limits: Limits) -> Result<Document, ParseError> {
    let (table, large) = nodes(&text, limits)?;
    match LargeObject::all(&large) {
        Ok(large) => Ok(Document::new(text.into_text(), table, large)),
        Err(NoMemory) => Err(no_memory_behind(text.text(), limits)),
    }
}

/// Reads a JSON text into a value.
pub(super) fn read_value(bytes: &[u8], limits: Limits) -> Result<Value, ParseError> {
    if limits.need_nodes() {
        let document = read_document(bytes, limits)?;
        return value_of_nodes(document.source(), document.table(), ROOT).map_err(|NoMemory| no_memory_behind(document.source(), limits));
    }
    if bytes.len() <= limits.longest as usize
        && let Some(value) = faultless::value(bytes, limits)
    {
        return Ok(value);
    }
    let (text, (table, _)) = read_nodes(bytes, limits)?;
    value_of_nodes(text.text(), &table, ROOT).map_err(|NoMemory| no_memory_behind(text.text(), limits))
}

/// Like [`check_value`], for bytes that may not be UTF-8.
#[expect(unsafe_code, reason = "the standard library has no function that takes the word of another check")]
pub(super) fn check_value_in_bytes(bytes: &[u8]) -> Result<&str, ParseError> {
    if is_valid(bytes, Utf8::Unknown) {
        // SAFETY: `is_valid` has found the bytes to be UTF-8.
        return Ok(trim(unsafe { str::from_utf8_unchecked(bytes) }));
    }
    check_value(check(bytes, Limits::NONE)?)
}

/// Checks that `text` is a JSON text, and returns the value in it without the whitespace around it.
pub(super) fn check_value(text: &str) -> Result<&str, ParseError> {
    if !is_valid(text.as_bytes(), Utf8::Known) {
        check_length(text)?;
        check_padded(&Padded::copy(text).map_err(|NoMemory| no_memory_for_text(Limits::NONE))?)?;
    }
    Ok(trim(text))
}

/// Whether `bytes` are UTF-8 and a JSON text. If there's too little memory to find out, they aren't.
fn is_valid(bytes: &[u8], utf8: Utf8) -> bool {
    bytes.len() <= Limits::NONE.longest as usize && at_best_level(CheckText::Bytes(bytes, utf8))
}

/// Removes the whitespace around a value. Most texts have none, so this looks for it first.
fn trim(text: &str) -> &str {
    let is_plain = |byte: Option<&u8>| byte.is_some_and(|&byte| byte > b' ');
    if is_plain(text.as_bytes().first()) && is_plain(text.as_bytes().last()) {
        text
    } else {
        text.trim_matches(WHITESPACE)
    }
}

/// Like [`check_value`], for a text that keeps its buffer. If it's long, the parser reads it right there and not in a
/// copy.
pub(super) fn check_value_owned(text: String) -> Result<String, ParseError> {
    let mut text = if text.len() <= StackRoom::LONGEST {
        check_value(&text)?;
        text
    } else {
        check_length(&text)?;
        let text = Padded::new(text).map_err(|NoMemory| no_memory_for_text(Limits::NONE))?;
        check_padded(&text)?;
        text.into_text()
    };
    text.truncate(text.trim_end_matches(WHITESPACE).len());
    let start = text.len() - text.trim_start_matches(WHITESPACE).len();
    text.drain(..start);
    Ok(text)
}

/// Checks that `text` isn't too long for the parser.
fn check_length(text: &str) -> Result<(), ParseError> {
    if text.len() <= Limits::NONE.longest as usize {
        Ok(())
    } else {
        Err(first_error(text.as_bytes(), Limits::NONE))
    }
}

/// Checks that `text` is a JSON text.
fn check_padded(text: &Padded) -> Result<(), ParseError> {
    if at_best_level(CheckText::Padded(text)) {
        return Ok(());
    }
    // The message says which container is still open, and only the nodes know that.
    nodes(text, Limits::NONE)?;
    Ok(())
}

/// Reads a JSON text, and returns a copy of it together with its nodes.
pub(super) fn read_nodes(bytes: &[u8], limits: Limits) -> Result<(Padded, Nodes), ParseError> {
    let text = copy_checked(bytes, limits)?;
    let nodes = nodes(&text, limits)?;
    Ok((text, nodes))
}

/// Returns the error for a text if there's no memory to copy it.
fn no_memory_for_text(limits: Limits) -> ParseError {
    ParseError::of_fault(Fault::no_memory(0), &[], limits)
}

/// Returns the error for `text` if memory runs out after the whole text has been read.
fn no_memory_behind(text: &str, limits: Limits) -> ParseError {
    ParseError::of_fault(Fault::no_memory(text.len()), text.as_bytes(), limits)
}

/// Returns the bytes as a text if they're UTF-8 and not too many. Otherwise the error is their first fault, which can
/// be a different one.
fn check(bytes: &[u8], limits: Limits) -> Result<&str, ParseError> {
    // The vectors of the check only pay off from one block on.
    let text = if bytes.len() < 64 {
        str::from_utf8(bytes).ok()
    } else {
        basic::from_utf8(bytes).ok()
    };
    match text {
        Some(text) if text.len() <= limits.longest as usize => Ok(text),
        Some(_) | None => Err(first_error(bytes, limits)),
    }
}

/// Returns a copy of the bytes if they're UTF-8 and not too many. Otherwise the error is the same as that of [`check`].
fn copy_checked(bytes: &[u8], limits: Limits) -> Result<Padded, ParseError> {
    if bytes.len() <= limits.longest as usize
        && let Some(text) = Padded::copy_checked(bytes, Utf8::Unknown, baseline()).map_err(|NoMemory| no_memory_for_text(limits))?
    {
        return Ok(text);
    }
    Err(first_error(bytes, limits))
}

/// Like [`check`], for bytes that become a text in the same buffer.
#[expect(unsafe_code, reason = "the standard library has no function that takes the word of another check")]
fn into_text(bytes: Vec<u8>, limits: Limits) -> Result<String, ParseError> {
    check(&bytes, limits)?;
    // SAFETY: `check` has found the bytes to be UTF-8, and nothing has changed them since.
    Ok(unsafe { String::from_utf8_unchecked(bytes) })
}

/// Returns the nodes of a text up to its first fault, and that fault.
///
/// Only a text that's refused, or a location that wants its path, comes this way. So there's one copy of the parser core
/// for it, with what every CPU has.
#[inline(never)]
pub(super) fn nodes_up_to_fault(text: &Padded, limits: Limits) -> (TableBuilder, Result<(), Fault>) {
    // No text has that many levels or values.
    let (levels, values) = (limits.max_depth.unwrap_or(usize::MAX), limits.max_values.unwrap_or(usize::MAX));
    let table = TableBuilder::new(limits.expected_length(text.text().len()));
    let mut limited = Limited::new(table, levels, ValuesLeft(values));
    let end = parser::read(&text.lend(), &mut limited, baseline());
    (limited.into_parts().0, end)
}

/// Returns the nodes of a text, or the error for its first fault.
fn nodes(text: &Padded, limits: Limits) -> Result<Nodes, ParseError> {
    let source = text.text();
    let (table, end) = nodes_up_to_fault(text, limits);
    let Err(fault) = end else {
        let (table, large) = table.finish();
        if limits.need_nodes() {
            match duplicate(source, &table) {
                Ok(None) => {}
                Ok(Some(error)) => return Err(error),
                Err(NoMemory) => return Err(no_memory_behind(source, limits)),
            }
        }
        return Ok((table, large));
    };
    Err(error_of(fault, table, source, limits))
}

/// Returns the error for the text `source`, in which the parser has stopped at `fault`. `table` has the nodes before
/// that.
fn error_of(fault: Fault, table: TableBuilder, source: &str, limits: Limits) -> ParseError {
    let innermost = if fault.is_end() { table.innermost() } else { None };
    // Everything in the table comes before the fault, so a duplicate key there comes first. If there's no memory to
    // look for one, nobody knows whether the fault is the first error.
    if limits.need_nodes() {
        match duplicate(source, &table.cut_off()) {
            Ok(None) => {}
            Ok(Some(error)) => return error,
            Err(NoMemory) => return no_memory_behind(source, limits),
        }
    }
    let error = ParseError::of_fault(fault, source.as_bytes(), limits);
    match innermost {
        Some((container, bracket)) => error.inside((container, Location::new(source, bracket))),
        None => error,
    }
}

/// Returns the error for the first duplicate key in the text `source`, whose nodes are in `table`. Fails if there's no
/// memory for the search.
///
/// Kept out of line because it's large. The compiler would inline it into the same function as the parser core, which
/// would slow the core down.
#[inline(never)]
fn duplicate(source: &str, table: &Table) -> Result<Option<ParseError>, NoMemory> {
    let Some(Duplicate { first, second }) = duplicates::first(source, table)? else {
        return Ok(None);
    };
    let key = memory::boxed(table.key(source, second))?;
    let location = |key: Node| Location::new(source, key.span());
    Ok(Some(ParseError::duplicate_key(key, location(first), location(second))))
}

/// Returns what comes before the first byte that isn't UTF-8, or the whole text.
pub(super) fn valid_start(bytes: &[u8]) -> &str {
    bytes.utf8_chunks().next().map_or("", |chunk| chunk.valid())
}

/// Returns the first error of bytes that aren't UTF-8 or are too many.
///
/// The part before the offending byte can have a fault of its own, and then that one comes first. If the part only ends
/// too early, or is a complete text, the offending byte is what's wrong.
#[cold]
#[inline(never)]
fn first_error(bytes: &[u8], limits: Limits) -> ParseError {
    let (before, fault) = readable_start(bytes, limits);
    let before = Padded::copy(before).map_err(|NoMemory| no_memory_for_text(limits));
    match before.and_then(|before| nodes(&before, limits)) {
        Err(error) if error.kind() != ParseErrorKind::UnexpectedEnd => error,
        Ok(_) | Err(_) => ParseError::of_fault(fault, bytes, limits),
    }
}

/// Returns the part of the bytes in front of the first one that can't be read, and why that one can't: it isn't UTF-8,
/// or it's past the longest text.
pub(super) fn readable_start(bytes: &[u8], limits: Limits) -> (&str, Fault) {
    let longest = limits.longest as usize;
    // A character has at most four bytes, so four more than the limit show whether one crosses it.
    let start = bytes.get(..longest.saturating_add(4)).unwrap_or(bytes);
    let valid = valid_start(start);
    let (kind, offset) = if valid.len() > longest {
        // The character that crosses the limit starts at most three bytes before it.
        let crossing = (0..=3)
            .map(|bytes| longest.saturating_sub(bytes))
            .find(|&offset| valid.is_char_boundary(offset));
        (FaultKind::TooLarge, crossing.unwrap_or(longest))
    } else {
        (FaultKind::InvalidUtf8, valid.len())
    };
    (valid.get(..offset).unwrap_or(valid), Fault::new(kind, offset))
}

#[cfg(test)]
mod tests;
