//! Writes the nodes of a document while its text is read.
//!
//! The mark of an open container is the number of its node. The text itself has the mark [`NONE`].

use crate::{
    document::{Decoded, NONE, NodeKind, TableBuilder},
    inline_text::Text,
    kind::Container,
    memory::NoMemory,
    parse::build::{Build, Innermost, Refusal},
};

const _: () = assert!(Innermost::TEXT.mark == NONE);

impl Build for TableBuilder {
    #[inline]
    fn null(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Null, 0, start, end)
    }

    #[inline]
    fn bool(&mut self, bool: bool, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(if bool { NodeKind::True } else { NodeKind::False }, 0, start, end)
    }

    #[inline]
    fn number(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Number, 0, start, end)
    }

    #[inline]
    fn string(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::String, 0, start, end)
    }

    #[inline]
    fn escaped_string(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::EscapedString, decoded, start, end)
    }

    #[inline]
    fn key(&mut self, _text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::Key, 0, start, end)
    }

    #[inline]
    fn escaped_key(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory> {
        self.add(NodeKind::EscapedKey, decoded, start, end)
    }

    #[inline]
    fn open(&mut self, innermost: &mut Innermost, container: Container, start: usize) -> Result<(), Refusal> {
        innermost.mark = self.open_container(container, innermost.mark, innermost.children, start)?;
        innermost.enter(Some(container), 0);
        Ok(())
    }

    #[inline]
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

    #[inline]
    fn decoded(&mut self) -> Option<&mut Decoded> {
        Some(self.decoded_strings())
    }
}
