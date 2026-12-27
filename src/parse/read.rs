//! Turns bytes into a document or a value, or into the error for their first fault.
//!
//! UTF-8 is checked first and for the whole text, because that's fast, and the parser core then only has to deal with
//! ASCII. When a text is refused, everything that can be wrong with it is put in the order of the text, and the first
//! fault becomes the error.

use crate::{
    document::{Document, LargeObject, Node, ROOT, Table, TableBuilder},
    location::Location,
    memory::{self, NoMemory},
    parse::{
        ParseError,
        ParseErrorKind,
        build::{Build, Check, CountValues, Limited, Uncounted, ValueOfText, ValuesLeft},
        duplicates::{self, Duplicate},
        fault::{Fault, FaultKind},
        limits::Limits,
        padded::{PADDING, Padded, PaddedText},
        parser,
    },
    value::Value,
    value_ref::value_of_nodes,
};
use alloc::{string::String, vec::Vec};
use simdutf8::basic;

/// If the caller limits the depth or the values, the nodes only get space up front for this many bytes of text.
const LIMITED: usize = 4096;

/// The longest text, in bytes, that's copied to the stack for a check. For such a text an allocation would take longer
/// than the check.
const SHORT: usize = 256;

/// The whitespace of RFC 8259 section 2.
const WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

/// The nodes of a text, and the numbers of the objects among them that need an index.
type Nodes = (Table, Vec<u32>);

/// Reads a JSON text into a document, which gets a copy of the text.
pub(super) fn read_document(bytes: &[u8], limits: Limits) -> Result<Document, ParseError> {
    let (text, nodes) = read_nodes(bytes, limits)?;
    document(text, nodes, limits)
}

/// Reads a JSON text into a document, which keeps the buffer of the text.
pub(super) fn read_document_owned(bytes: Vec<u8>, limits: Limits) -> Result<Document, ParseError> {
    let text = Padded::new(into_text(bytes, limits)?).map_err(|NoMemory| no_memory_for_text(limits))?;
    let nodes = nodes(&text, limits)?;
    document(text, nodes, limits)
}

/// Reads a JSON text into a value.
pub(super) fn read_value(bytes: &[u8], limits: Limits) -> Result<Value, ParseError> {
    if limits.need_nodes() {
        let (text, (table, _)) = read_nodes(bytes, limits)?;
        return value_of_nodes(text.text(), &table, ROOT).map_err(|NoMemory| no_memory_behind(text.text(), limits));
    }
    let text = Padded::copy(check(bytes, limits)?).map_err(|NoMemory| no_memory_for_text(limits))?;
    let mut value = ValueOfText::new(text.text());
    match parse(&text, limits, &mut value) {
        Ok(()) => value.finish().map_err(|NoMemory| no_memory_behind(text.text(), limits)),
        // The message says which container is still open, and a value doesn't know where one starts.
        Err(fault) if fault.is_end() => {
            drop(value);
            nodes(&text, limits).and(Err(ParseError::of_fault(fault, text.text().as_bytes(), limits)))
        }
        Err(fault) => Err(ParseError::of_fault(fault, text.text().as_bytes(), limits)),
    }
}

/// Like [`check_value`], for bytes that may not be UTF-8.
pub(super) fn check_value_in_bytes(bytes: &[u8]) -> Result<&str, ParseError> {
    check_value(check(bytes, Limits::NONE)?)
}

/// Checks that `text` is a JSON text, and returns the value in it without the whitespace around it.
pub(super) fn check_value(text: &str) -> Result<&str, ParseError> {
    let mut room = [0; SHORT + PADDING];
    let short = PaddedText::copy_to(&mut room, text);
    if short.is_none_or(|short| parser::read(&short, &mut Check::default()).is_err()) {
        check_length(text)?;
        check_padded(&Padded::copy(text).map_err(|NoMemory| no_memory_for_text(Limits::NONE))?)?;
    }
    Ok(text.trim_matches(WHITESPACE))
}

/// Like [`check_value`], for a text that keeps its buffer. If it's long, the parser reads it right there and not in a
/// copy.
pub(super) fn check_value_owned(text: String) -> Result<String, ParseError> {
    let mut text = if text.len() <= SHORT {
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
    match parser::read(&text.lend(), &mut Check::default()) {
        Ok(()) => Ok(()),
        // The message says which container is still open, and only the nodes know that.
        Err(fault) => nodes(text, Limits::NONE).and(Err(ParseError::of_fault(fault, text.text().as_bytes(), Limits::NONE))),
    }
}

/// Reads a JSON text, and returns a copy of it together with its nodes.
pub(super) fn read_nodes(bytes: &[u8], limits: Limits) -> Result<(Padded, Nodes), ParseError> {
    let text = Padded::copy(check(bytes, limits)?).map_err(|NoMemory| no_memory_for_text(limits))?;
    let nodes = nodes(&text, limits)?;
    Ok((text, nodes))
}

/// Creates the document of a text that has been read.
fn document(text: Padded, (table, large): Nodes, limits: Limits) -> Result<Document, ParseError> {
    match LargeObject::all(text.text(), &table, &large) {
        Ok(large) => Ok(Document::new(text.into_text(), table, large)),
        Err(NoMemory) => Err(no_memory_behind(text.text(), limits)),
    }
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
    match basic::from_utf8(bytes) {
        Ok(text) if text.len() <= limits.longest as usize => Ok(text),
        Ok(_) | Err(_) => Err(first_error(bytes, limits)),
    }
}

/// Like [`check`], for bytes that become a text in the same buffer.
#[expect(unsafe_code, reason = "the standard library has no function that takes the word of another check")]
fn into_text(bytes: Vec<u8>, limits: Limits) -> Result<String, ParseError> {
    check(&bytes, limits)?;
    // SAFETY: `check` has found the bytes to be UTF-8, and nothing has changed them since.
    Ok(unsafe { String::from_utf8_unchecked(bytes) })
}

/// Passes what the text says to `build`, up to the first fault.
fn parse<B: Build>(text: &Padded, limits: Limits, build: &mut B) -> Result<(), Fault> {
    match (limits.max_depth, limits.max_values) {
        (None, None) => parser::read(&text.lend(), build),
        (Some(levels), None) => parse_within(text, levels, Uncounted, build),
        // No text has that many levels.
        (levels, Some(values)) => parse_within(text, levels.unwrap_or(usize::MAX), ValuesLeft(values), build),
    }
}

/// Passes what the text says to `build`, up to the first fault. A container below `levels` levels is a fault too, and
/// so is a value when `values` has none left. Kept out of line, because it's another copy of the parser core.
#[inline(never)]
fn parse_within<B: Build, C: CountValues>(text: &Padded, levels: usize, values: C, build: &mut B) -> Result<(), Fault> {
    parser::read(&text.lend(), &mut Limited::new(build, levels, values))
}

/// Returns the nodes of a text up to its first fault, and that fault.
///
/// Everything that needs a table calls this function. If a second one passed a table to the parser core, the compiler
/// would no longer inline the core where the table is, and every node would cost a load and a store of the length of
/// the list.
#[inline(never)]
pub(super) fn nodes_up_to_fault(text: &Padded, limits: Limits) -> (TableBuilder, Result<(), Fault>) {
    let source = text.text();
    // With such a limit a text can be refused after a few bytes, so it doesn't get space for all its nodes at once.
    let expected = if limits.need_counting() { source.len().min(LIMITED) } else { source.len() };
    let mut table = TableBuilder::new(expected);
    let end = parse(text, limits, &mut table);
    (table, end)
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
    // look for one, the fault is what is known to be wrong.
    if limits.need_nodes()
        && let Ok(Some(error)) = duplicate(source, &table.cut_off())
    {
        return error;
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
    let before = valid.get(..offset).unwrap_or(valid);
    let before = Padded::copy(before).map_err(|NoMemory| no_memory_for_text(limits));
    match before.and_then(|before| nodes(&before, limits)) {
        Err(error) if error.kind() != ParseErrorKind::UnexpectedEnd => error,
        Ok(_) | Err(_) => ParseError::of_fault(Fault::new(kind, offset), bytes, limits),
    }
}

#[cfg(test)]
mod tests;
