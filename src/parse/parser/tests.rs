//! The nodes and the faults of the core, by hand and against a slow parser that follows RFC 8259 rule by rule.

mod by_hand;
#[cfg(not(miri))]
mod by_the_reference;
mod changed_texts;

use crate::{
    document::{Table, TableBuilder},
    parse::{ParseError, ParseErrorKind, fault::Fault, limits::Limits, padded::Padded, parser::read},
};

/// The nodes of `text`, or its first fault.
fn nodes(text: &str) -> Result<Table, Fault> {
    let mut table = TableBuilder::new(text.len());
    read(&Padded::copy(text).unwrap().lend(), &mut table).map(|()| table.finish().0)
}

/// The text of the node of `source` with this number, if it has one.
fn text_of<'a>(table: &'a Table, source: &'a str, node: u32) -> Option<&'a str> {
    table.text(source, table.node(node)?)
}

/// The kind of an error and the offset of its first byte.
fn kind_and_start(error: &ParseError) -> (ParseErrorKind, usize) {
    (error.kind(), error.location().span().start())
}

/// Asserts that `text` is refused for `kind` at `offset`.
fn assert_fault(text: &str, kind: ParseErrorKind, offset: usize) {
    let fault = nodes(text).expect_err(text);
    let error = ParseError::of_fault(fault, text.as_bytes(), Limits::NONE);
    assert_eq!(kind_and_start(&error), (kind, offset), "{text:?}");
}
