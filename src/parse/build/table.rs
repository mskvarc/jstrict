//! Writes the nodes of a document while its text is read.
//!
//! The mark of an open container is the number of its node. The text itself has the mark [`NONE`].

#![expect(
    clippy::inline_always,
    reason = "there are several copies of the parser core, and a call for each node would take as long as reading it"
)]

use crate::{
    document::{Decoded, NONE, NodeKind, TableBuilder},
    inline_text::Text,
    kind::Container,
    memory::NoMemory,
    parse::build::{Build, Innermost, Refusal},
};

const _: () = assert!(Innermost::TEXT.mark == NONE);

impl Build for TableBuilder {
    #[inline(always)]
    fn null(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Null, 0, start, end)
    }

    #[inline(always)]
    fn bool(&mut self, bool: bool, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(if bool { NodeKind::True } else { NodeKind::False }, 0, start, end)
    }

    #[inline(always)]
    fn number(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Number, 0, start, end)
    }

    #[inline(always)]
    fn string(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::String, 0, start, end)
    }

    #[inline(always)]
    fn escaped_string(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::EscapedString, decoded, start, end)
    }

    #[inline(always)]
    fn key(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Key, 0, start, end)
    }

    #[inline(always)]
    fn escaped_key(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::EscapedKey, decoded, start, end)
    }

    #[inline(always)]
    fn open(&mut self, innermost: &mut Innermost, container: Container, start: usize) -> Result<(), Refusal> {
        innermost.mark = self.open_container(container, innermost.mark, innermost.children, start)?;
        innermost.enter(Some(container), 0);
        Ok(())
    }

    #[inline(always)]
    fn close(&mut self, innermost: &mut Innermost, end: usize) -> Result<(), NoMemory> {
        match self.close_container(innermost.mark, innermost.children, end)? {
            Some((container, around, children)) => {
                innermost.mark = around;
                innermost.enter(Some(container), children);
            }
            None => *innermost = Innermost::TEXT,
        }
        Ok(())
    }

    #[inline(always)]
    fn take_decoded(&mut self) -> Option<Decoded> {
        Some(TableBuilder::take_decoded(self))
    }

    #[inline(always)]
    fn put_decoded(&mut self, decoded: Decoded) {
        TableBuilder::put_decoded(self, decoded);
    }
}
