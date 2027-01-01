//! Reads any type straight from a text, without a document in between.
//!
//! [`Part`] shows one value of the text to the visitor of a type, while the reader of `parse` stands at its first
//! byte. `containers` goes through the items of an array and the members of an object, and `variant` reads the variant
//! of an enum.
//!
//! # Every error comes from the document
//!
//! A text that isn't JSON is an error whatever a type makes of its start, and an error knows its location. This reader
//! would get both wrong, since it finds a wrong type before it has seen the rest of the text, and it doesn't keep any
//! locations. So [`read`] only returns a type that everything went well for. After anything else the caller reads the
//! text into a document and the type from there, which gives the right error.
//!
//! A type can also ignore an error of one of its parts and go on. The reader may be in the middle of that part then, so
//! the whole attempt is [spoiled](Reading::spoil) by any error, no matter what the type makes of it.

#![expect(
    clippy::inline_always,
    reason = "what a type asks for is known where it asks, and then only a small part of these is left"
)]

mod containers;
mod variant;

use crate::{
    error::Error,
    number::{Number, measured::ShortInteger},
    parse::{self, Literal, TextCursor, read_text},
    serde::{depth::Depth, deserializer::number, json_text, plain_number::Decimals, recognition::OwnQuestions},
};
use alloc::string::String;
use serde_core::{
    Deserializer,
    de::{DeserializeSeed, Error as _, Visitor},
    forward_to_deserialize_any,
};

/// Reads a text with `seed`, or returns `None` if anything was wrong with the text or the type.
pub(super) fn read<T, S: for<'a> DeserializeSeed<'a, Value = T>>(text: &[u8], seed: S) -> Option<T> {
    read_text(text, |cursor| whole(cursor, seed))
}

/// Like [`read`], for a text that is a `str`, whose UTF-8 nobody has to check again.
pub(super) fn read_str<T, S: for<'a> DeserializeSeed<'a, Value = T>>(text: &str, seed: S) -> Option<T> {
    parse::read_str(text, |cursor| whole(cursor, seed))
}

/// Reads the value at `cursor` with `seed`. Returns `None` if anything was wrong, or if the text has more than that value.
fn whole<T, S: for<'a> DeserializeSeed<'a, Value = T>>(cursor: TextCursor<'_>, seed: S) -> Option<T> {
    let mut reading = Reading {
        cursor,
        decoded: String::new(),
        is_spoiled: false,
    };
    let value = reading.part(seed, Depth::of_a_type()).ok()?;
    (!reading.is_spoiled && reading.cursor.is_at_end()).then_some(value)
}

/// The text that a type is read from.
struct Reading<'a> {
    /// The text and the position in it.
    cursor: TextCursor<'a>,
    /// The memory for strings with an escape.
    decoded: String,
    /// Whether anything has gone wrong, so that nothing that was read counts.
    is_spoiled: bool,
}

/// The error that a type gets for a fault in the text. Nobody else sees it.
const SPOILED: &str = "the text has to be read into a document";

impl<'a> Reading<'a> {
    /// Reads the next value with `seed`. If the type leaves the value alone, it's skipped.
    #[inline(always)]
    fn part<S: DeserializeSeed<'a>>(&mut self, seed: S, depth: Depth) -> Result<S::Value, Error> {
        let start = self.cursor.place();
        match seed.deserialize(Part::new(self, depth)) {
            Ok(value) => {
                if self.cursor.place() == start {
                    self.skip()?;
                }
                Ok(value)
            }
            Err(error) => Err(self.spoil(error)),
        }
    }

    /// Returns what a visitor has `read`. If that's an error, the attempt is spoiled, because the type may keep the error for
    /// itself.
    #[inline(always)]
    fn check<T>(&mut self, read: Result<T, Error>) -> Result<T, Error> {
        match read {
            Ok(read) => Ok(read),
            Err(error) => Err(self.spoil(error)),
        }
    }

    /// Moves over the next value.
    #[inline(always)]
    fn skip(&mut self) -> Result<(), Error> {
        self.cursor.skip().ok_or_else(|| self.give_up())
    }

    /// Moves over the next value and returns its text.
    fn text(&mut self) -> Result<&'a str, Error> {
        self.cursor.text().ok_or_else(|| self.give_up())
    }

    /// Marks everything as spoiled, and returns the error.
    #[cold]
    #[inline(never)]
    fn spoil(&mut self, error: Error) -> Error {
        self.is_spoiled = true;
        error
    }

    /// Gives up at a fault of the text, or at something that this reader leaves to the document.
    #[cold]
    #[inline(never)]
    fn give_up(&mut self) -> Error {
        self.spoil(Error::custom(SPOILED))
    }
}

/// One value of the text, whose first byte the reader is at.
struct Part<'r, 'a> {
    /// The text.
    reading: &'r mut Reading<'a>,
    /// How deep the value is in the whole text.
    depth: Depth,
    /// How the crate's types recognize this deserializer.
    questions: OwnQuestions,
}

impl<'r, 'a> Part<'r, 'a> {
    /// The next value, which is at `depth`.
    #[inline]
    fn new(reading: &'r mut Reading<'a>, depth: Depth) -> Part<'r, 'a> {
        Part {
            reading,
            depth,
            questions: OwnQuestions::default(),
        }
    }

    /// Runs `show` with the same value inside an option or a newtype struct.
    #[inline(always)]
    fn wrapped<T>(self, show: impl FnOnce(Part<'_, 'a>) -> Result<T, Error>) -> Result<T, Error> {
        let Ok(depth) = self.depth.wrapped() else {
            return Err(self.reading.give_up());
        };
        let read = show(Part::new(self.reading, depth));
        self.reading.check(read)
    }

    /// Shows the value to `visitor` as what it is.
    #[inline(never)]
    fn show<V: Visitor<'a>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.reading.cursor.first() {
            b'"' => self.show_string(visitor),
            b'[' => containers::show_items_to_any(self.reading, self.depth, visitor),
            b'{' => containers::show_members(self.reading, self.depth, visitor),
            b'-' | b'0'..=b'9' => self.show_number(visitor, |number, visitor| number::show(number, Decimals::Exact, visitor)),
            _ => {
                let read = match self.reading.cursor.literal() {
                    Some(Literal::Null) => visitor.visit_unit(),
                    Some(Literal::False) => visitor.visit_bool(false),
                    Some(Literal::True) => visitor.visit_bool(true),
                    None => return Err(self.reading.give_up()),
                };
                self.reading.check(read)
            }
        }
    }

    /// Shows the string that starts here, or whatever else it is.
    #[inline(always)]
    fn show_string<V: Visitor<'a>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.reading.cursor.plain_string() {
            Some(string) => self.reading.check(visitor.visit_borrowed_str(string)),
            None => self.show_other_string(visitor),
        }
    }

    /// The same for a string with an escape, and for what isn't a string.
    #[cold]
    #[inline(never)]
    fn show_other_string<V: Visitor<'a>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.reading.cursor.first() != b'"' {
            return self.show(visitor);
        }
        let read = match self.reading.cursor.string(&mut self.reading.decoded) {
            Some(string) => visitor.visit_str(string),
            None => return Err(self.reading.give_up()),
        };
        self.reading.check(read)
    }

    /// Shows the number that starts here with `show`, or whatever else it is.
    #[cold]
    #[inline(never)]
    fn show_number<V: Visitor<'a>>(self, visitor: V, show: impl FnOnce(&Number, V) -> Result<V::Value, Error>) -> Result<V::Value, Error> {
        if !matches!(self.reading.cursor.first(), b'-' | b'0'..=b'9') {
            return self.show(visitor);
        }
        match self.reading.cursor.number() {
            Some(number) => self.reading.check(show(number, visitor)),
            None => Err(self.reading.give_up()),
        }
    }
}

/// The methods for the integer types. A short integer goes to the visitor right away, and `number` has the others.
macro_rules! deserialize_integers {
    ($($method:ident)*) => {$(
        #[inline(always)]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.reading.cursor.short_integer() {
                Some(ShortInteger::Unsigned(integer)) => self.reading.check(visitor.visit_u64(integer)),
                Some(ShortInteger::Negative(integer)) => self.reading.check(visitor.visit_i64(integer)),
                None => self.show_number(visitor, number::show_as_integer),
            }
        }
    )*};
}

/// The methods for the float types, each with the function in `number` for what isn't a float of the type.
macro_rules! deserialize_floats {
    ($($method:ident $visit:ident $show:ident;)*) => {$(
        #[inline(always)]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.reading.cursor.float() {
                Some(float) => self.reading.check(visitor.$visit(float)),
                None => self.show_number(visitor, number::$show),
            }
        }
    )*};
}

impl<'de> Deserializer<'de> for Part<'_, 'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.show(visitor)
    }

    deserialize_integers! {
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64 deserialize_i128
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64 deserialize_u128
    }

    deserialize_floats! {
        deserialize_f32 visit_f32 show_as_f32;
        deserialize_f64 visit_f64 show_as_f64;
    }

    /// Shows `true` and `false`, and everything else as what it is.
    #[inline]
    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if !matches!(self.reading.cursor.first(), b't' | b'f') {
            return self.show(visitor);
        }
        match self.reading.cursor.literal() {
            Some(literal) => self.reading.check(visitor.visit_bool(literal == Literal::True)),
            None => Err(self.reading.give_up()),
        }
    }

    #[inline]
    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.show_string(visitor)
    }

    #[inline]
    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.reading.cursor.first() == b'[' {
            containers::show_items(self.reading, self.depth, visitor)
        } else {
            self.show(visitor)
        }
    }

    #[inline]
    fn deserialize_tuple<V: Visitor<'de>>(self, _length: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_tuple_struct<V: Visitor<'de>>(self, _name: &'static str, _length: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.reading.cursor.first() == b'{' {
            containers::show_members(self.reading, self.depth, visitor)
        } else {
            self.show(visitor)
        }
    }

    #[inline]
    fn deserialize_struct<V: Visitor<'de>>(self, _name: &'static str, _fields: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        self.deserialize_map(visitor)
    }

    #[inline(always)]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.reading.cursor.first() != b'n' {
            return self.wrapped(|part| visitor.visit_some(part));
        }
        match self.reading.cursor.literal() {
            Some(_) => self.reading.check(visitor.visit_none()),
            None => Err(self.reading.give_up()),
        }
    }

    #[inline]
    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        match name {
            json_text::NAME | json_text::NUMBER_NAME => match self.reading.cursor.first() {
                b'-' | b'0'..=b'9' | b'[' | b'{' => {
                    let text = self.reading.text()?;
                    self.reading.check(visitor.visit_bytes(text.as_bytes()))
                }
                _ => self.show(visitor),
            },
            json_text::RAW_NAME => {
                let text = self.reading.text()?;
                self.reading.check(visitor.visit_borrowed_bytes(text.as_bytes()))
            }
            _ => self.wrapped(|part| visitor.visit_newtype_struct(part)),
        }
    }

    #[inline]
    fn deserialize_enum<V: Visitor<'de>>(self, _name: &'static str, _variants: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        match self.reading.cursor.first() {
            b'"' => variant::show_name(self.reading, visitor),
            b'{' => variant::show_member(self.reading, self.depth, visitor),
            _ => self.show(visitor),
        }
    }

    /// Reads the name of a field or a variant, which has to be a string, as in a document.
    #[inline]
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.reading.cursor.first() == b'"' {
            self.show_string(visitor)
        } else {
            Err(self.reading.give_up())
        }
    }

    /// Skips the value, however deep it is.
    #[inline]
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.reading.skip()?;
        self.reading.check(visitor.visit_unit())
    }

    forward_to_deserialize_any! {
        char bytes byte_buf unit unit_struct
    }

    #[inline]
    fn is_human_readable(&self) -> bool {
        self.questions.answer()
    }
}

#[cfg(test)]
mod tests {
    use crate::serde::from_text;
    use alloc::{collections::BTreeMap, string::String, vec, vec::Vec};
    use core::marker::PhantomData;
    use serde_core::de::{DeserializeOwned, IgnoredAny};

    /// Reads a type, which is a seed that knows nothing else.
    fn read<T: DeserializeOwned>(text: &[u8]) -> Option<T> {
        from_text::read(text, PhantomData)
    }

    /// What fits is read here and not by way of a document, which nobody would notice from outside.
    #[test]
    fn a_type_that_fits_needs_no_document() {
        assert_eq!(read(b" [1, 2 ,3 ] "), Some(vec![1_u8, 2, 3]));
        assert_eq!(read(b"[1.5,[]]"), Some((1.5, Vec::<u8>::new())));
        assert_eq!(read(br#""\u0061b""#), Some(String::from("ab")));
        assert_eq!(
            read(br#"{"a": null, "\n": true}"#),
            Some(BTreeMap::from([(String::from("a"), None), (String::from("\n"), Some(true))]))
        );
        assert!(read::<IgnoredAny>(br#"[{"a": [1, "b"]}]"#).is_some());
        for text in ["[1", "[1] 2", "[1,]", "[256]", "[\"a\"]", "\u{feff}[1]"] {
            assert_eq!(read::<Vec<u8>>(text.as_bytes()), None, "{text}");
        }
    }

    /// A `str` takes a way of its own past the check of its UTF-8, short or long, in ASCII or not.
    #[test]
    fn a_str_is_read_like_its_bytes() {
        let long = alloc::format!("[\"{}\", \"\u{e9}\u{20ac}\u{1f600}\"]", "a\u{e9}".repeat(3000));
        for text in ["[\"a\", \"\u{e9}\u{20ac}\u{1f600}\"]", long.as_str(), "[\"a\"", "[1]"] {
            let expected: Option<Vec<String>> = read(text.as_bytes());
            assert_eq!(from_text::read_str(text, PhantomData), expected, "{text}");
            assert_eq!(expected.is_some(), text.ends_with("\"]"), "{text}");
        }
    }
}
