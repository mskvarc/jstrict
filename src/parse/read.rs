//! Turns bytes into a document or a value, or into the error for their first fault.
//!
//! UTF-8 is checked first and for the whole text, because that's fast, and the parser core then only has to deal with
//! ASCII. When a text is refused, everything that can be wrong with it is put in the order of the text, and the first
//! fault becomes the error.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    document::{Document, LargeObject, Node, ROOT, Table, TableBuilder},
    location::Location,
    memory::{self, NoMemory},
    parse::{
        ParseError,
        ParseErrorKind,
        WHITESPACE,
        build::{Build, Check, CountValues, Limited, Uncounted, ValueOfText, ValuesLeft},
        duplicates::{self, Duplicate},
        fault::{Fault, FaultKind},
        limits::Limits,
        padded::{PADDING, Padded, PaddedText},
        parser,
    },
    scan::{
        at_best_level,
        level::{Level, Task},
    },
    value::{Room, Value},
    value_ref::value_of_nodes,
};
use alloc::{string::String, vec::Vec};
use simdutf8::basic;

/// If the caller limits the depth or the values, the nodes only get space up front for this many bytes of text.
const LIMITED: usize = 4096;

/// The longest text, in bytes, that's copied to the stack for a check. For such a text an allocation would take longer
/// than the check.
const SHORT: usize = 256;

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
    let text = copy_checked(bytes, limits)?;
    let mut room = Room::new();
    let mut value = ValueOfText::new(text.text().as_bytes(), &mut room);
    let end = at_best_level(Parse {
        text: &text,
        limits,
        build: &mut value,
    });
    match end {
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
#[expect(unsafe_code, reason = "the standard library has no function that takes the word of another check")]
pub(super) fn check_value_in_bytes(bytes: &[u8]) -> Result<&str, ParseError> {
    if bytes.len() <= SHORT {
        return check_value(check(bytes, Limits::NONE)?);
    }
    check_padded(&copy_checked(bytes, Limits::NONE)?)?;
    // SAFETY: `copy_checked` has found the bytes to be UTF-8.
    Ok(trim(unsafe { str::from_utf8_unchecked(bytes) }))
}

/// Checks that `text` is a JSON text, and returns the value in it without the whitespace around it.
pub(super) fn check_value(text: &str) -> Result<&str, ParseError> {
    if !is_short_and_valid(text) {
        check_length(text)?;
        check_padded(&Padded::copy(text).map_err(|NoMemory| no_memory_for_text(Limits::NONE))?)?;
    }
    Ok(trim(text))
}

/// Whether `text` is a JSON text of at most [`SHORT`] bytes. The smaller of the two rooms takes less time to clear.
fn is_short_and_valid(text: &str) -> bool {
    let is_valid = |room: &mut [u8]| PaddedText::copy_to(room, text.as_bytes()).is_some_and(|text| at_best_level(CheckGrammar(text)).is_ok());
    if text.len() <= SHORT / 8 {
        is_valid(&mut [0; SHORT / 8 + PADDING])
    } else {
        text.len() <= SHORT && is_valid(&mut [0; SHORT + PADDING])
    }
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
    match at_best_level(CheckGrammar(text.lend())) {
        Ok(()) => Ok(()),
        // The message says which container is still open, and only the nodes know that.
        Err(fault) => nodes(text, Limits::NONE).and(Err(ParseError::of_fault(fault, text.text().as_bytes(), Limits::NONE))),
    }
}

/// Reads a JSON text, and returns a copy of it together with its nodes.
pub(super) fn read_nodes(bytes: &[u8], limits: Limits) -> Result<(Padded, Nodes), ParseError> {
    let text = copy_checked(bytes, limits)?;
    let nodes = nodes(&text, limits)?;
    Ok((text, nodes))
}

/// Creates the document of a text that has been read.
fn document(text: Padded, (table, large): Nodes, limits: Limits) -> Result<Document, ParseError> {
    match LargeObject::all(&large) {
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

/// Returns a copy of the bytes if they're UTF-8 and not too many. Otherwise the error is the same as that of [`check`].
fn copy_checked(bytes: &[u8], limits: Limits) -> Result<Padded, ParseError> {
    if bytes.len() <= limits.longest as usize
        && let Some(text) = Padded::copy_checked(bytes).map_err(|NoMemory| no_memory_for_text(limits))?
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

/// Checks the grammar of a text and keeps nothing of it.
struct CheckGrammar<'t>(PaddedText<'t>);

impl Task for CheckGrammar<'_> {
    type Answer = Result<(), Fault>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Result<(), Fault> {
        parser::read(&self.0, &mut Check::default(), level)
    }
}

/// Passes what a text says to a [`Build`], up to the first fault.
struct Parse<'t, 'b, B> {
    /// The text.
    text: &'t Padded,
    /// What it's refused for besides a fault.
    limits: Limits,
    /// What gets the values and the keys.
    build: &'b mut B,
}

impl<B: Build> Task for Parse<'_, '_, B> {
    type Answer = Result<(), Fault>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Result<(), Fault> {
        let Parse { text, limits, build } = self;
        match (limits.max_depth, limits.max_values) {
            (None, None) => parser::read(&text.lend(), build, level),
            (Some(levels), None) => level.run(ParseWithin {
                text,
                levels,
                values: Uncounted,
                build,
            }),
            // No text has that many levels.
            (levels, Some(values)) => level.run(ParseWithin {
                text,
                levels: levels.unwrap_or(usize::MAX),
                values: ValuesLeft(values),
                build,
            }),
        }
    }
}

/// Passes what a text says to a [`Build`], up to the first fault. A container below `levels` levels is a fault too, and
/// so is a value when `values` has none left. It runs in a function of its own, because it's another copy of the parser
/// core.
struct ParseWithin<'t, 'b, B, C> {
    /// The text.
    text: &'t Padded,
    /// How many levels a value may have.
    levels: usize,
    /// How many values may still come.
    values: C,
    /// What gets the values and the keys.
    build: &'b mut B,
}

impl<B: Build, C: CountValues> Task for ParseWithin<'_, '_, B, C> {
    type Answer = Result<(), Fault>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Result<(), Fault> {
        let ParseWithin { text, levels, values, build } = self;
        parser::read(&text.lend(), &mut Limited::new(build, levels, values), level)
    }
}

/// Reads the nodes of a text up to its first fault, and that fault.
struct ReadNodes<'t> {
    /// The text.
    text: &'t Padded,
    /// What it's refused for besides a fault.
    limits: Limits,
}

impl Task for ReadNodes<'_> {
    type Answer = (TableBuilder, Result<(), Fault>);

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> (TableBuilder, Result<(), Fault>) {
        let ReadNodes { text, limits } = self;
        let length = text.text().len();
        // With such a limit a text can be refused after a few bytes, so it doesn't get space for all its nodes at once.
        let expected = if limits.need_counting() { length.min(LIMITED) } else { length };
        let mut table = TableBuilder::new(expected);
        let end = Parse {
            text,
            limits,
            build: &mut table,
        }
        .at(level);
        (table, end)
    }
}

/// Returns the nodes of a text up to its first fault, and that fault.
///
/// Everything that needs a table calls this function. If a second one passed a table to the parser core, the compiler
/// would no longer inline the core where the table is, and every node would cost a load and a store of the length of
/// the list.
#[inline(never)]
pub(super) fn nodes_up_to_fault(text: &Padded, limits: Limits) -> (TableBuilder, Result<(), Fault>) {
    at_best_level(ReadNodes { text, limits })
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
