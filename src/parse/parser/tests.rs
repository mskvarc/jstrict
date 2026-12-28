//! The nodes and the faults of the core, by hand and against a slow parser that follows RFC 8259 rule by rule.

mod by_hand;
#[cfg(not(miri))]
mod by_the_reference;
mod changed_texts;
mod without_a_fault;

use crate::{
    document::{Table, TableBuilder},
    parse::{ParseError, ParseErrorKind, fault::Fault, limits::Limits, padded::Padded, parser::read},
    scan::{
        at_every_level,
        baseline,
        level::{Level, Task},
    },
};

/// The nodes of `text`, or its first fault. Every level gives the same answer.
fn nodes(text: &str) -> Result<Table, Fault> {
    let text = Padded::copy(text).unwrap();
    let answer = nodes_at(&text, baseline());
    at_every_level(SameNodes {
        text: &text,
        expected: &answer,
    });
    answer
}

/// The nodes of `text` as the core at this level reads them.
fn nodes_at<L: Level>(text: &Padded, level: L) -> Result<Table, Fault> {
    let mut table = TableBuilder::new(text.text().len());
    read(&text.lend(), &mut table, level).map(|()| table.finish().0)
}

/// Reads a text at a level, and compares the answer with the one of another level.
#[derive(Clone, Copy)]
struct SameNodes<'t> {
    /// The text.
    text: &'t Padded,
    /// The answer of the other level.
    expected: &'t Result<Table, Fault>,
}

impl Task for SameNodes<'_> {
    type Answer = ();

    fn at<L: Level>(self, level: L) {
        assert_eq!(nodes_at(self.text, level), *self.expected, "{:?}", self.text.text());
    }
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
