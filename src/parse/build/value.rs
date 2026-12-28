//! Builds a value while its text is read.
//!
//! A value doesn't need the nodes of a document, so they are never written. The parser core is the same for both, so
//! both accept the same texts.

use crate::{
    document::{Decoded, unquoted},
    kind::Container,
    memory::NoMemory,
    number::NumberBuf,
    parse::build::{Build, Innermost, Refusal},
    value::{Str, Value, ValueBuilder},
};

/// A value that's being built from a text.
pub(in crate::parse) struct ValueOfText<'a> {
    /// The text it's built from.
    source: &'a str,
    /// The string with an escape that was read last, until the value has its own copy.
    decoded: Decoded,
    /// What has been built so far.
    value: ValueBuilder,
}

impl<'a> ValueOfText<'a> {
    /// Starts building a value from the text `source`.
    pub(in crate::parse) fn new(source: &'a str) -> ValueOfText<'a> {
        ValueOfText {
            source,
            decoded: Decoded::default(),
            value: ValueBuilder::new(source.len()),
        }
    }

    /// Returns the value once the whole text has been read. By then the parser has always handed one over. If there's
    /// none all the same, this fails, so that no other value takes its place.
    pub(in crate::parse) fn finish(self) -> Result<Value, NoMemory> {
        self.value.finish().ok_or(NoMemory)
    }

    /// Returns a copy of the string with an escape that was read last, whose number is `decoded`, and clears the buffer
    /// for the next one.
    #[inline]
    fn take_decoded(&mut self, decoded: u32) -> Result<Str, NoMemory> {
        let text = self.decoded.get(decoded).ok_or(NoMemory)?;
        let text = Str::part_of(text, 0..text.len())?;
        self.decoded.clear();
        Ok(text)
    }
}

impl Build for ValueOfText<'_> {
    #[inline]
    fn null(&mut self, _start: usize, _end: usize) -> Result<(), NoMemory> {
        self.value.value(Value::Null)
    }

    #[inline]
    fn bool(&mut self, bool: bool, _start: usize, _end: usize) -> Result<(), NoMemory> {
        self.value.value(Value::Bool(bool))
    }

    #[inline]
    fn number(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.value(Value::Number(NumberBuf::part_of(self.source, start..end)?))
    }

    #[inline]
    fn string(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.value(Value::String(Str::part_of(self.source, unquoted(start, end))?))
    }

    #[inline]
    fn escaped_string(&mut self, decoded: u32, _start: usize, _end: usize) -> Result<(), NoMemory> {
        let string = self.take_decoded(decoded)?;
        self.value.value(Value::String(string))
    }

    #[inline]
    fn key(&mut self, start: usize, end: usize) -> Result<(), NoMemory> {
        self.value.key(Str::part_of(self.source, unquoted(start, end))?)
    }

    #[inline]
    fn escaped_key(&mut self, decoded: u32, _start: usize, _end: usize) -> Result<(), NoMemory> {
        let key = self.take_decoded(decoded)?;
        self.value.key(key)
    }

    #[inline]
    fn open(&mut self, innermost: &mut Innermost, container: Container, _start: usize) -> Result<(), Refusal> {
        innermost.enter(Some(container), 0);
        match container {
            Container::Object => self.value.open_object()?,
            Container::Array => self.value.open_array()?,
        }
        Ok(())
    }

    #[inline]
    fn close(&mut self, innermost: &mut Innermost, _end: usize) -> Result<(), NoMemory> {
        self.value.close()?;
        match self.value.innermost() {
            Some((container, parts)) => innermost.enter(Some(container), count(parts)),
            None => innermost.enter(None, 0),
        }
        Ok(())
    }

    #[inline]
    fn decoded(&mut self) -> Option<&mut Decoded> {
        Some(&mut self.decoded)
    }
}

/// Converts a number of parts to the type that [`Innermost`] counts in. A text always has fewer than `u32::MAX` parts,
/// because it can't have more bytes than that.
fn count(parts: usize) -> u32 {
    u32::try_from(parts).unwrap_or(u32::MAX)
}
