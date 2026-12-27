//! The strings of a text that contain an escape, in decoded form.

use crate::{
    document::table::narrow,
    memory::{self, NoMemory},
};
use alloc::{string::String, vec::Vec};

/// The decoded strings of a text, one after the other.
///
/// An escape is longer than the character it represents. So all the strings together are shorter than the text, there
/// are fewer of them than bytes, and [`narrow`] holds every number here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Decoded {
    /// All the strings, joined.
    text: String,
    /// Where each string ends in `text`, which is also where the next one starts.
    ends: Vec<u32>,
}

impl Decoded {
    /// Returns the string with this number.
    pub(crate) fn get(&self, string: u32) -> Option<&str> {
        let string = string as usize;
        let end = *self.ends.get(string)?;
        let start = match string.checked_sub(1) {
            Some(before) => *self.ends.get(before)?,
            None => 0,
        };
        self.text.get(start as usize..end as usize)
    }

    /// Appends `run` to the string that's being written. Fails if the allocation does.
    pub(crate) fn push_str(&mut self, run: &str) -> Result<(), NoMemory> {
        memory::reserve(&mut self.text, run.len())?;
        self.text.push_str(run);
        Ok(())
    }

    /// Appends `character` to the string that's being written. Fails if the allocation does.
    pub(crate) fn push(&mut self, character: char) -> Result<(), NoMemory> {
        memory::reserve(&mut self.text, character.len_utf8())?;
        self.text.push(character);
        Ok(())
    }

    /// Removes every string and keeps the capacity for the next ones.
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.ends.clear();
    }

    /// Ends the string that's being written, and returns its number. Fails if there's no memory to record where it
    /// ends.
    pub(crate) fn finish(&mut self) -> Result<u32, NoMemory> {
        let string = narrow(self.ends.len());
        memory::push(&mut self.ends, narrow(self.text.len()))?;
        Ok(string)
    }
}

#[cfg(test)]
mod tests {
    use crate::document::decoded::Decoded;

    #[test]
    fn each_string_comes_back_by_its_number() {
        let mut decoded = Decoded::default();
        let strings = ["", "a\n", "", "\u{e9}", ""];
        for (number, string) in (0..).zip(strings) {
            decoded.push_str(string).unwrap();
            assert_eq!(decoded.finish(), Ok(number));
        }
        decoded.push('b').unwrap();
        decoded.push('\u{1f600}').unwrap();
        decoded.push_str("c").unwrap();
        assert_eq!(decoded.finish(), Ok(5));
        for (number, string) in (0..).zip(strings) {
            assert_eq!(decoded.get(number), Some(string));
        }
        assert_eq!(decoded.get(5), Some("b\u{1f600}c"));
        assert_eq!(decoded.get(6), None);
    }
}
