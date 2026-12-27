//! Writes the text of the canonical form.
//!
//! A single loop goes through the value and keeps a list of the open containers. When it reaches an object, it adds the
//! members to a second list, with the last one in canonical order first, and then takes them off the end one by one.
//! The members of a nested object go after the remaining ones, so one list is enough for all open objects.

use crate::{
    canonical::error::CanonicalError,
    number::push_nearest_double,
    value_ref::{ArrayRefIter, Member, ObjectRef, ValueRef, View},
    write::write_quoted,
};
use alloc::{borrow::ToOwned, string::String, vec::Vec};
use core::cmp::Ordering;

/// An open container.
enum Open<'a> {
    /// An array, with its remaining items.
    Array(ArrayRefIter<'a>),
    /// An object, with the number of members in the list that belong to the objects around it.
    Object(usize),
}

/// A canonical text that's still being written.
#[derive(Default)]
struct Text<'a> {
    /// The text so far.
    written: String,
    /// The containers around whatever comes next, the outermost one first.
    open: Vec<Open<'a>>,
    /// The remaining members of all open objects.
    members: Vec<(&'a str, ValueRef<'a>)>,
}

/// Writes the canonical text of a value and returns it.
///
/// `pass_on` gets the text so far from time to time and can take it out, so that a long one doesn't have to be in
/// memory as a whole.
pub(super) fn text_of<E: From<CanonicalError>>(value: ValueRef<'_>, mut pass_on: impl FnMut(&mut String) -> Result<(), E>) -> Result<String, E> {
    let mut text = Text::default();
    let mut next = Some(value);
    while let Some(value) = next {
        text.write(value)?;
        // `separate` has to see the bracket of a container that was just opened.
        if !text.ends_with_opening() {
            pass_on(&mut text.written)?;
        }
        next = text.advance();
    }
    Ok(text.written)
}

impl<'a> Text<'a> {
    /// Writes a value. An array or an object is only opened.
    fn write(&mut self, value: ValueRef<'a>) -> Result<(), CanonicalError> {
        match value.view() {
            View::Null => self.written.push_str("null"),
            View::Bool(bool) => self.written.push_str(if bool { "true" } else { "false" }),
            View::Number(number) => {
                push_nearest_double(number, &mut self.written).ok_or_else(|| CanonicalError::number_out_of_range(number.to_owned(), value.location()))?;
            }
            View::String(string) => self.write_string(string),
            View::Array(array) => {
                self.written.push('[');
                self.open.push(Open::Array(array.iter()));
            }
            View::Object(object) => {
                self.written.push('{');
                self.open.push(Open::Object(self.members.len()));
                self.add_members(object)?;
            }
        }
        Ok(())
    }

    /// Writes whatever is between the last value and the next one, and returns the next one. If there isn't one, it
    /// closes everything.
    fn advance(&mut self) -> Option<ValueRef<'a>> {
        while let Some(innermost) = self.open.last_mut() {
            match innermost {
                Open::Array(items) => {
                    if let Some(item) = items.next() {
                        self.separate();
                        return Some(item);
                    }
                    self.written.push(']');
                }
                Open::Object(around) => {
                    if self.members.len() > *around
                        && let Some((key, value)) = self.members.pop()
                    {
                        self.separate();
                        self.write_string(key);
                        self.written.push(':');
                        return Some(value);
                    }
                    self.written.push('}');
                }
            }
            self.open.pop();
        }
        None
    }

    /// Writes a comma, unless a container was just opened. This works because no value ends with an opening bracket.
    fn separate(&mut self) {
        if !self.ends_with_opening() {
            self.written.push(',');
        }
    }

    /// Whether the text ends with an opening bracket.
    fn ends_with_opening(&self) -> bool {
        self.written.ends_with(['[', '{'])
    }

    /// Writes a string with its quotation marks and escapes.
    fn write_string(&mut self, string: &str) {
        let written = write_quoted(string, &mut self.written);
        debug_assert!(written.is_ok(), "a `String` takes every text");
    }

    /// Adds the members of an object to the remaining ones, the last one in canonical order first.
    ///
    /// # Errors
    ///
    /// Fails if two members have the same key.
    fn add_members(&mut self, object: ObjectRef<'a>) -> Result<(), CanonicalError> {
        let around = self.members.len();
        self.members.extend(object);
        let added = self.members.get_mut(around..).unwrap_or_default();
        // Few keys have a character that takes surrogates in UTF-16. Without one, the order is the order of the bytes,
        // which takes less work to compare.
        let has_surrogates = |key: &str| key.bytes().any(|byte| byte >= 0xF0);
        let is_plain = !added.iter().any(|(key, _)| has_surrogates(key));
        let order = if is_plain { str::cmp } else { by_code_units };
        added.sort_unstable_by(|(left, _), (right, _)| order(right, left));
        let is_unique = added.windows(2).all(|pair| !matches!(pair, [(one, _), (other, _)] if one == other));
        if !is_unique && let Some(error) = duplicate_key(object) {
            return Err(error);
        }
        Ok(())
    }
}

/// Returns the error for the first member whose key an earlier member already has.
fn duplicate_key(object: ObjectRef<'_>) -> Option<CanonicalError> {
    let second = object.duplicates().next()?;
    let first = object.members().find(|first| first.key() == second.key());
    Some(CanonicalError::duplicate_key(
        second.key(),
        first.and_then(Member::key_location),
        second.key_location(),
    ))
}

/// Compares two keys by their UTF-16 code units (RFC 8785 section 3.2.3).
///
/// This is the order of their UTF-8 bytes, with one exception. A character past U+FFFF takes two surrogates in UTF-16,
/// from D800 to DFFF, which come before the characters from U+E000 to U+FFFF. In UTF-8 such a character starts with F0
/// or more, while the ones from U+E000 on start with EE or EF. So EE and EF are moved after the others here. At the
/// first bytes in which two keys differ, either both start a character or neither does.
fn by_code_units(left: &str, right: &str) -> Ordering {
    let rank = |byte: u8| if matches!(byte, 0xEE | 0xEF) { byte | 0x10 } else { byte };
    left.bytes().map(rank).cmp(right.bytes().map(rank))
}

#[cfg(test)]
mod tests {
    use crate::canonical::text::by_code_units;
    use alloc::{format, string::String};

    #[test]
    fn keys_are_compared_as_their_utf_16_code_units() {
        let characters = "\0a\u{7f}\u{80}\u{7ff}\u{800}\u{d7ff}\u{e000}\u{efff}\u{f000}\u{ffff}\u{10000}\u{1d11e}\u{10ffff}";
        let texts = characters
            .chars()
            .flat_map(|first| characters.chars().map(move |second| format!("{first}{second}")))
            .chain(characters.chars().map(|only| format!("{only}")))
            .chain([String::new()]);
        for left in texts.clone().step_by(if cfg!(miri) { 17 } else { 1 }) {
            for right in texts.clone() {
                assert_eq!(
                    by_code_units(&left, &right),
                    left.encode_utf16().cmp(right.encode_utf16()),
                    "{left:?} and {right:?}"
                );
            }
        }
    }
}
