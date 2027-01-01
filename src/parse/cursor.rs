//! Reads a text one token after the other, without keeping any of it.
//!
//! [`TextCursor`] is for code that knows what it wants from a text, such as a type that is read through serde. It stands
//! at the first byte of a value or a key, which [`TextCursor::first`] shows. Each method that reads something moves right
//! behind it, and [`TextCursor::next`] goes on from there to the next item or member.
//!
//! The cursor doesn't remember which containers are open. Whoever goes into one also has to ask for its end. It doesn't
//! say what a fault is either, only that there is one. The document of the same text knows that better.

#![expect(clippy::inline_always, reason = "every token goes through these, and what they return has to stay in registers")]

use crate::{
    number::{Number, float::Nearest, measured::ShortInteger, normal::Sign},
    parse::{
        build::Check,
        fault::Stopped,
        limits::Limits,
        padded::{Padded, StackRoom, Utf8},
        parser,
        source::{Byte, Place, Reading, Source, whitespace::Turn},
        token::{self, Behind, Literal, Tokens},
    },
    scan::{
        Baseline,
        at_best_level,
        baseline,
        level::{Level, Task},
    },
};
use alloc::string::String;

mod number;

/// Runs `read` with a cursor at the start of a text. Returns `None` if `read` does, if the bytes aren't UTF-8 or too many,
/// or if there's no memory for them.
#[inline]
pub(crate) fn read_text<T>(bytes: &[u8], read: impl FnOnce(TextCursor<'_>) -> Option<T>) -> Option<T> {
    read_bytes(bytes, Utf8::Unknown, read)
}

/// Like [`read_text`], for a text that is a `str`, so that nothing looks at its UTF-8 a second time.
#[inline]
pub(crate) fn read_str<T>(text: &str, read: impl FnOnce(TextCursor<'_>) -> Option<T>) -> Option<T> {
    read_bytes(text.as_bytes(), Utf8::Known, read)
}

/// Runs `read` with a cursor at the start of `bytes`, which are checked to be UTF-8 unless `utf8` says that they are.
#[inline]
fn read_bytes<T>(bytes: &[u8], utf8: Utf8, read: impl FnOnce(TextCursor<'_>) -> Option<T>) -> Option<T> {
    // There's only one call of `read`, whatever the text is copied to, because it can be a lot of code.
    let (mut room, long);
    let text = if bytes.len() <= StackRoom::LONGEST {
        room = StackRoom::new();
        room.copy_checked(bytes, utf8, baseline())?
    } else if bytes.len() <= Limits::NONE.longest as usize {
        long = Padded::copy_checked(bytes, utf8, baseline()).ok()??;
        long.lend()
    } else {
        return None;
    };
    read(TextCursor::new(&Reading::new(text)))
}

/// A text, and a place in it. Only [`read_text`] and [`read_str`] create one, so the text is UTF-8.
#[derive(Clone, Copy)]
pub(crate) struct TextCursor<'a> {
    /// The tokens of the text.
    tokens: Tokens<'a, Baseline>,
    /// The first byte of the next value or key, or the byte right behind what was read last. At the end of the text it's
    /// a zero byte.
    at: Byte<'a>,
}

/// What comes after an item or a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    /// Another one.
    Another,
    /// Nothing, because the container has ended.
    Nothing,
    /// Something else, which is a fault.
    Fault,
}

impl<'a> TextCursor<'a> {
    /// Creates a cursor at the value of the text.
    #[inline]
    fn new(reading: &'a Reading<'a>) -> TextCursor<'a> {
        let tokens = Tokens::new(Source::new(reading), baseline());
        TextCursor { tokens, at: tokens.first() }
    }

    /// Returns the first byte of the next value or key, or 0 at the end of the text.
    #[inline(always)]
    pub(crate) fn first(&self) -> u8 {
        self.at.value()
    }

    /// Returns the place of the cursor.
    #[inline(always)]
    pub(crate) fn place(&self) -> Place<'a> {
        self.at.place()
    }

    /// Goes into the array that starts here, to its first item. If it's empty, this goes behind it.
    #[inline(always)]
    pub(crate) fn enter_array(&mut self) -> Next {
        self.enter(b']')
    }

    /// Goes into the object that starts here, to its first key. If it's empty, this goes behind it.
    #[inline(always)]
    pub(crate) fn enter_object(&mut self) -> Next {
        self.enter(b'}')
    }

    /// Goes into the container that starts here and ends with `end`.
    #[inline(always)]
    fn enter(&mut self, end: u8) -> Next {
        let behind = self.at.behind();
        let first = behind.byte();
        self.at = if first.value() > b' ' { first } else { self.token_on_inner_line(behind) };
        if self.first() != end {
            return Next::Another;
        }
        self.at = self.at.behind().byte();
        Next::Nothing
    }

    /// Returns the first byte behind the whitespace after an opening bracket. It tells the text that the lines are one level
    /// further in from here on, so that the next ones are where it expects them.
    #[inline(never)]
    fn token_on_inner_line(&self, behind: Place<'a>) -> Byte<'a> {
        self.tokens.token_on_line(behind, Turn::In)
    }

    /// Goes on from right behind an item to the next one, or behind the array.
    #[inline(always)]
    pub(crate) fn next_item(&mut self) -> Next {
        match self.place().token_behind_comma() {
            Some(first) => {
                self.at = first;
                Next::Another
            }
            None => self.next_item_or_end(),
        }
    }

    /// The same for the last item and for whitespace.
    #[inline(never)]
    fn next_item_or_end(&mut self) -> Next {
        let behind = self.tokens.behind_item(self.place()).ok();
        self.go_on(behind)
    }

    /// Goes on from right behind a member to the next key, or behind the object.
    #[inline(always)]
    pub(crate) fn next_member(&mut self) -> Next {
        match self.place().quote_behind_comma() {
            Some(quote) => {
                self.at = quote;
                Next::Another
            }
            None => self.next_member_or_end(),
        }
    }

    /// The same for the last member and for whitespace.
    #[inline(never)]
    fn next_member_or_end(&mut self) -> Next {
        let behind = self.tokens.behind_member(self.place()).ok();
        self.go_on(behind)
    }

    /// Goes to what comes `behind` an item or a member, if that isn't a fault.
    #[inline(always)]
    fn go_on(&mut self, behind: Option<Behind<'a>>) -> Next {
        match behind {
            Some(Behind::Next(first)) => {
                self.at = first;
                Next::Another
            }
            Some(Behind::Closed(bracket)) => {
                self.at = bracket.behind().byte();
                Next::Nothing
            }
            None => Next::Fault,
        }
    }

    /// Reads a string without an escape. If there's something else, this returns `None` and stays where it is.
    #[expect(unsafe_code, reason = "`text_until` relies on where the end comes from")]
    #[inline(always)]
    pub(crate) fn plain_string(&mut self) -> Option<&'a str> {
        let end = plain_string_end(self.at)?;
        // SAFETY: `plain_string_end` has found a quotation mark here, and another one at `end`.
        let string = unsafe { self.text_until(end) };
        self.at = end.behind().byte();
        Some(string)
    }

    /// Reads the key of a member without an escape and goes on to the value. If there's something else, this returns `None`
    /// and stays where it is.
    #[expect(unsafe_code, reason = "`text_until` relies on where the end comes from")]
    #[inline(always)]
    pub(crate) fn plain_key(&mut self) -> Option<&'a str> {
        let end = plain_key_end(self.at)?;
        // SAFETY: `plain_key_end` has found a quotation mark here, and another one at `end`.
        let key = unsafe { self.text_until(end) };
        let behind = end.behind();
        self.at = match behind.token_behind_colon() {
            Some(first) => first,
            None => self.value_behind_whitespace(behind)?,
        };
        Some(key)
    }

    /// Returns the first byte of the value whose key ends at `behind`, or `None` if there's no colon.
    #[inline(never)]
    fn value_behind_whitespace(&self, behind: Place<'a>) -> Option<Byte<'a>> {
        self.tokens.colon(behind).ok()
    }

    /// Returns the text of the string that starts here.
    ///
    /// # Safety
    ///
    /// There's a quotation mark at the cursor, and `end` is another one behind it.
    #[expect(unsafe_code, reason = "every string and every key goes through here, and the checks would be a part of its time")]
    #[inline(always)]
    unsafe fn text_until(&self, end: Byte<'a>) -> &'a str {
        // SAFETY: the text of a cursor is UTF-8. The caller has made sure that this starts right after a quotation mark and
        // ends right before a later one. So the two places are in order, and no character crosses them.
        unsafe { self.tokens.source().text_between(self.at.behind(), end.place()) }
    }

    /// Reads any string, and puts it into `decoded` without its escapes. Returns `None` if there's a fault or something
    /// else.
    #[cold]
    #[inline(never)]
    pub(crate) fn string<'r>(&mut self, decoded: &'r mut String) -> Option<&'r str> {
        if self.first() != b'"' {
            return None;
        }
        let stop = self.tokens.string_end(self.at);
        decoded.clear();
        self.at = self.tokens.unescape(self.at, stop, decoded).ok()?.byte();
        Some(decoded)
    }

    /// Reads any key and goes on to the value, as [`TextCursor::string`] does for a string.
    #[cold]
    #[inline(never)]
    pub(crate) fn key<'r>(&mut self, decoded: &'r mut String) -> Option<&'r str> {
        let key = self.string(decoded)?;
        self.at = self.tokens.colon(self.place()).ok()?;
        Some(key)
    }

    /// Reads a number as the nearest float. If there's something else or the number is past the range of the type, this
    /// returns `None` and stays where it is.
    #[inline(always)]
    pub(crate) fn float<F: Nearest>(&mut self) -> Option<F> {
        let (float, end) = number::float(self.tokens.source(), self.at)?;
        self.at = end.byte();
        Some(float)
    }

    /// Reads an integer of up to 19 digits. If there's something else, this returns `None` and stays where it is.
    #[inline(always)]
    pub(crate) fn short_integer(&mut self) -> Option<ShortInteger> {
        let (magnitude, end) = number::magnitude(self.tokens.source(), self.at)?;
        let sign = if self.first() == b'-' { Sign::Minus } else { Sign::Plus };
        let integer = ShortInteger::new(sign, magnitude)?;
        self.at = end.byte();
        Some(integer)
    }

    /// Reads a number, or returns `None` if there's a fault or something else.
    #[inline]
    pub(crate) fn number(&mut self) -> Option<&'a Number> {
        let (number, end) = number::number(self.tokens.source(), self.at)?;
        self.at = end;
        Some(number)
    }

    /// Reads `null`, `false` or `true`, or returns `None` if there's something else.
    #[inline(always)]
    pub(crate) fn literal(&mut self) -> Option<Literal> {
        let (literal, behind) = token::literal(self.at)?;
        self.at = behind.byte();
        Some(literal)
    }

    /// Moves over a value of any kind and depth and the whitespace after it. Returns `None` if there's a fault.
    #[inline(never)]
    pub(crate) fn skip(&mut self) -> Option<()> {
        self.at = at_best_level(Skip(*self)).ok()?;
        Some(())
    }

    /// Does the same and returns the text of the value as it is in the source.
    #[expect(unsafe_code, reason = "the borders of a value are known to be borders of characters")]
    pub(crate) fn text(&mut self) -> Option<&'a str> {
        let start = self.place();
        self.skip()?;
        // SAFETY: the text of a cursor is UTF-8. A value starts with an ASCII character, so `start` is the border of one. The
        // byte before the new place is ASCII too, because it's the last one of the value or whitespace. Whatever comes right
        // after an ASCII byte starts a character. The parser only moves forward, so the places are in order.
        let text = unsafe { self.tokens.source().text_between(start, self.place()) };
        Some(text.trim_end_matches([' ', '\t', '\n', '\r']))
    }

    /// Whether nothing but whitespace is left.
    #[inline]
    pub(crate) fn is_at_end(self) -> bool {
        self.tokens.end(self.tokens.token(self.at.place())).is_ok()
    }
}

// These two take a place and return another one, and don't change the cursor themselves, as `number` explains.

/// Returns the closing quotation mark of the string that starts at `quote`. Returns `None` if there's no string or if it has
/// an escape or a fault.
#[inline(never)]
fn plain_string_end(quote: Byte<'_>) -> Option<Byte<'_>> {
    (quote.value() == b'"')
        .then(|| quote.behind().string_end(baseline()).byte())
        .filter(|end| end.value() == b'"')
}

/// Like [`plain_string_end`], for a key.
#[inline(never)]
fn plain_key_end(quote: Byte<'_>) -> Option<Byte<'_>> {
    (quote.value() == b'"')
        .then(|| quote.behind().key_end(baseline()).byte())
        .filter(|end| end.value() == b'"')
}

/// Reads the value that starts at a cursor, and returns the first byte of the token after it.
struct Skip<'a>(TextCursor<'a>);

impl<'a> Task for Skip<'a> {
    type Answer = Result<Byte<'a>, Stopped>;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Result<Byte<'a>, Stopped> {
        let tokens = Tokens::new(self.0.tokens.source(), level);
        parser::value(tokens, self.0.at, &mut Check::default())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        number::{Number, measured::ShortInteger},
        parse::{
            cursor::{Next, TextCursor, read_text},
            token::Literal,
        },
    };
    use alloc::{format, string::String};

    /// Runs `read` on a cursor at the start of `text`, and checks that nothing is left after it.
    fn read(text: &str, read: impl Fn(&mut TextCursor<'_>)) {
        // Texts of both lengths, the ones that go to the stack and the ones that don't.
        for spaces in [0, 300] {
            let text = format!("{}{text}", " ".repeat(spaces));
            let read_all = |mut cursor: TextCursor<'_>| {
                read(&mut cursor);
                cursor.is_at_end().then_some(())
            };
            assert_eq!(read_text(text.as_bytes(), read_all), Some(()), "{text}");
        }
    }

    /// The next line is only passed in one step if the text knows how far it's indented. A wrong guess is noticed and costs
    /// time, so nothing but the guess itself shows the difference.
    #[test]
    fn the_lines_in_a_container_are_expected_where_they_are() {
        let read = read_text(b"[\n    1,\n    {\n        \"a\": 2\n    }\n]", |mut cursor| {
            let guess = |cursor: &TextCursor<'_>| format!("{:?}", cursor.tokens.source().lines().get());
            let start = guess(&cursor);
            assert_eq!(cursor.enter_array(), Next::Another);
            let first = guess(&cursor);
            assert_ne!(first, start);
            assert!(cursor.short_integer().is_some() && cursor.next_item() == Next::Another);
            assert_eq!(guess(&cursor), first);
            assert_eq!(cursor.enter_object(), Next::Another);
            assert_ne!(guess(&cursor), first);
            assert!(cursor.plain_key().is_some() && cursor.short_integer().is_some());
            assert_eq!((cursor.next_member(), guess(&cursor)), (Next::Nothing, first));
            cursor.next_item();
            cursor.is_at_end().then_some(())
        });
        assert_eq!(read, Some(()));
    }

    #[test]
    fn a_cursor_goes_from_one_value_to_the_next() {
        read(r#" { "a" : [ 1,-2 , 2.5e1 ] ,"b":"c" , "d" : { } } "#, |cursor| {
            assert_eq!((cursor.first(), cursor.enter_object()), (b'{', Next::Another));
            assert_eq!((cursor.plain_key(), cursor.enter_array()), (Some("a"), Next::Another));
            assert_eq!((cursor.short_integer(), cursor.next_item()), (Some(ShortInteger::Unsigned(1)), Next::Another));
            assert_eq!((cursor.short_integer(), cursor.next_item()), (Some(ShortInteger::Negative(-2)), Next::Another));
            assert_eq!((cursor.float(), cursor.next_item()), (Some(25_f64), Next::Nothing));
            assert_eq!((cursor.next_member(), cursor.plain_key()), (Next::Another, Some("b")));
            assert_eq!((cursor.plain_string(), cursor.next_member()), (Some("c"), Next::Another));
            assert_eq!((cursor.plain_key(), cursor.enter_object()), (Some("d"), Next::Nothing));
            assert_eq!(cursor.next_member(), Next::Nothing);
        });
    }

    #[test]
    fn a_string_with_an_escape_is_read_by_another_method() {
        read(r#"{"\u0061b": "c\n"}"#, |cursor| {
            let mut decoded = String::new();
            assert_eq!((cursor.enter_object(), cursor.plain_key()), (Next::Another, None));
            assert_eq!(cursor.key(&mut decoded), Some("ab"));
            assert_eq!(cursor.plain_string(), None);
            assert_eq!(cursor.string(&mut decoded), Some("c\n"));
            assert_eq!(cursor.next_member(), Next::Nothing);
        });
    }

    #[test]
    fn what_is_something_else_stays_to_be_read() {
        read("[true, 1.5, 1e999]", |cursor| {
            assert_eq!(cursor.enter_array(), Next::Another);
            assert_eq!((cursor.plain_string(), cursor.short_integer(), cursor.float::<f64>()), (None, None, None));
            assert_eq!((cursor.literal(), cursor.next_item()), (Some(Literal::True), Next::Another));
            assert_eq!((cursor.short_integer(), cursor.literal()), (None, None));
            assert_eq!((cursor.float(), cursor.next_item()), (Some(1.5_f32), Next::Another));
            assert_eq!(cursor.float::<f64>(), None);
            assert_eq!(cursor.number().map(Number::as_str), Some("1e999"));
            assert_eq!(cursor.next_item(), Next::Nothing);
        });
    }

    #[test]
    fn a_skipped_value_is_checked_and_has_its_text() {
        read(r#"[ {"a": [1, "]"]} , 2]"#, |cursor| {
            assert_eq!((cursor.enter_array(), cursor.text()), (Next::Another, Some(r#"{"a": [1, "]"]}"#)));
            assert_eq!((cursor.next_item(), cursor.text()), (Next::Another, Some("2")));
            assert_eq!(cursor.next_item(), Next::Nothing);
        });
        assert_eq!(read_text(b"[1, x]", |mut cursor| cursor.skip()), None);
    }

    #[test]
    fn a_fault_is_noticed() {
        read("[1 2]", |cursor| {
            assert_eq!((cursor.enter_array(), cursor.text()), (Next::Another, Some("1")));
            assert_eq!(cursor.next_item(), Next::Fault);
            // Only the test goes on from here.
            assert_eq!(cursor.text(), Some("2"));
            assert_eq!(cursor.next_item(), Next::Nothing);
        });
        assert_eq!(read_text(b"\"\xff\"", |mut cursor| cursor.skip()), None);
        assert_eq!(read_text(b"1 2", |mut cursor| cursor.skip().filter(|()| cursor.is_at_end())), None);
    }
}
