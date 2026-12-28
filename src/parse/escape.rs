//! Decodes strings with an escape (RFC 8259 section 7).
//!
//! The characters between two escapes are copied 16 bytes at a time, in the same step that looks for the next escape. An
//! escape that is right is read by `parse::source`. If one isn't, it's read again from its offset with a check of every
//! byte, which finds out what is wrong and where.

use crate::{
    memory::NoMemory,
    parse::{
        expected::Expected,
        fault::{Fault, FaultKind, Stopped},
        source::{Byte, Place, Source},
    },
    scan::level::{Level, Task},
};

mod unescaped;

pub(super) use crate::parse::escape::unescaped::{Nobody, Receive, Unescaped};

/// Decodes the rest of a string.
pub(super) struct Decode<'a, R> {
    /// The text that the string is in.
    pub(super) source: Source<'a>,
    /// The first byte of the rest.
    pub(super) stop: Byte<'a>,
    /// What gets the string. It has what comes before the rest already.
    pub(super) receiver: R,
}

impl<'a, R: Receive> Task for Decode<'a, R> {
    /// The place after the closing quotation mark.
    type Answer = Result<Place<'a>, Stopped>;

    #[expect(
        clippy::inline_always,
        reason = "a function that takes a level has to be part of the one that is compiled for it"
    )]
    #[expect(unsafe_code, reason = "the bytes come from a text")]
    #[inline(always)]
    fn at<L: Level>(self, level: L) -> Result<Place<'a>, Stopped> {
        let Decode {
            source,
            stop,
            receiver: mut string,
        } = self;
        let end = decode(source, stop, &mut string, level);
        if end.is_ok() {
            // SAFETY: the string is made of characters. Between two escapes there are whole ones, because the text is
            // UTF-8 and a backslash or a quotation mark is never a part of another character. In between is one byte of
            // ASCII, or what `encode_utf8` has written.
            unsafe { string.finish() };
        } else {
            string.abandon();
        }
        end
    }
}

/// Decodes the rest of a string from `stop` on, and passes it to `string`. Returns the place after its closing quotation
/// mark.
#[expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]
#[inline(always)]
fn decode<'a, R: Receive, L: Level>(source: Source<'a>, stop: Byte<'a>, string: &mut R, level: L) -> Result<Place<'a>, Stopped> {
    let mut next = stop;
    loop {
        let place = next.place();
        let no_memory = |NoMemory| source.no_memory(source.offset(place));
        match next.value() {
            b'"' => return Ok(next.behind()),
            b'\\' => {
                if let Some((character, behind)) = place.short_escape() {
                    string.push_character([character, 0, 0, 0], 1).map_err(no_memory)?;
                    next = behind.byte();
                } else if let Some((character, behind)) = place.unicode_escape() {
                    let mut bytes = [0; 4];
                    let length = character.encode_utf8(&mut bytes).len();
                    string.push_character(bytes, length).map_err(no_memory)?;
                    next = behind.byte();
                } else {
                    return Err(source.stop(fault(source, source.offset(place))));
                }
            }
            _ => {
                let plain = place.plain(level);
                if plain.length == 0 {
                    return Err(source.stop_at(Expected::StringCharacter, place));
                }
                string.push(plain.block, plain.length).map_err(no_memory)?;
                next = plain.behind;
            }
        }
    }
}

/// Returns the fault of the escape whose backslash is at `start`.
#[cold]
#[inline(never)]
fn fault(source: Source<'_>, start: usize) -> Fault {
    match escape(source, start) {
        Ok(_) => Fault::new(FaultKind::InvalidEscape, start),
        Err(fault) => fault,
    }
}

/// Returns the character of the escape whose backslash is at `start`, and the offset after the escape.
fn escape(source: Source<'_>, start: usize) -> Result<(char, usize), Fault> {
    let invalid = Fault::new(FaultKind::InvalidEscape, start);
    let character = match source.get(start + 1) {
        Some(b'"') => '"',
        Some(b'\\') => '\\',
        Some(b'/') => '/',
        Some(b'b') => '\u{8}',
        Some(b'f') => '\u{c}',
        Some(b'n') => '\n',
        Some(b'r') => '\r',
        Some(b't') => '\t',
        Some(b'u') => return code_point(source, start),
        Some(_) => return Err(invalid),
        None => return Err(source.unexpected_at(Expected::Escape, start + 1)),
    };
    Ok((character, start + 2))
}

/// Returns the character of the `\u` escape at `start`, or of two of them that form a surrogate pair, and the offset
/// after what was read.
///
/// The second half has to follow immediately (section 7). If anything else is there, the first half is a lone
/// surrogate.
fn code_point(source: Source<'_>, start: usize) -> Result<(char, usize), Fault> {
    let lone = Fault::new(FaultKind::LoneSurrogate, start);
    let first = code_unit(source, start + 2, Fault::new(FaultKind::InvalidEscape, start))?;
    if !(0xd800..0xdc00).contains(&first) {
        return char::from_u32(first).map(|character| (character, start + 6)).ok_or(lone);
    }
    for (offset, expected) in [(start + 6, b'\\'), (start + 7, b'u')] {
        match source.get(offset) {
            Some(byte) if byte == expected => {}
            Some(_) => return Err(lone),
            None => return Err(source.unexpected_at(Expected::Escape, offset)),
        }
    }
    let second = code_unit(source, start + 8, lone)?;
    if !(0xdc00..0xe000).contains(&second) {
        return Err(lone);
    }
    let character = 0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00);
    char::from_u32(character).map(|character| (character, start + 12)).ok_or(lone)
}

/// Returns the value of the four hexadecimal digits at `start`. If there's another character among them, the fault is
/// `otherwise`.
fn code_unit(source: Source<'_>, start: usize, otherwise: Fault) -> Result<u32, Fault> {
    let mut unit = 0;
    for offset in start..start + 4 {
        let byte = source.get(offset).ok_or_else(|| source.unexpected_at(Expected::Escape, offset))?;
        let digit = char::from(byte).to_digit(16).ok_or(otherwise)?;
        unit = unit << 4 | digit;
    }
    Ok(unit)
}

#[cfg(test)]
mod tests {
    use crate::parse::{
        escape::escape,
        expected::Expected,
        fault::{Fault, FaultKind},
        padded::Padded,
        source::{Reading, Source},
    };
    use alloc::format;

    /// The character of the escape at `start` of `text`, and the offset behind it.
    fn read(text: &str, start: usize) -> Result<(char, usize), Fault> {
        escape(Source::new(&Reading::new(Padded::copy(text).unwrap().lend())), start)
    }

    #[test]
    fn every_escape_of_the_grammar_is_decoded() {
        // RFC 8259 section 7, with its own example of a surrogate pair at the end.
        for (text, character) in [
            (r#"\""#, '"'),
            (r"\\", '\\'),
            (r"\/", '/'),
            (r"\b", '\u{8}'),
            (r"\f", '\u{c}'),
            (r"\n", '\n'),
            (r"\r", '\r'),
            (r"\t", '\t'),
            (r"\u0000", '\0'),
            (r"\u005C", '\\'),
            (r"\u00e9", '\u{e9}'),
            (r"\uD7ff", '\u{d7ff}'),
            (r"\uE000", '\u{e000}'),
            (r"\uffFF", '\u{ffff}'),
            (r"\ud800\udc00", '\u{10000}'),
            (r"\uDBFF\uDFFF", '\u{10ffff}'),
            (r"\uD834\uDD1E", '\u{1d11e}'),
        ] {
            for behind in ["", "0", r"\", "\u{e9}"] {
                assert_eq!(read(&format!("ab{text}{behind}"), 2), Ok((character, 2 + text.len())), "{text}");
            }
        }
    }

    #[test]
    fn what_is_no_escape_is_a_fault_at_its_reverse_solidus() {
        for text in [
            r"\x",
            r"\U0041",
            r"\'",
            r"\ ",
            "\\\n",
            "\\\u{e9}",
            r"\u12G4",
            r"\u 123",
            r"\u+123",
            r#"\u12""#,
            r"\uDCxx",
            "\\u00\u{e9}0",
        ] {
            assert_eq!(read(text, 0), Err(Fault::new(FaultKind::InvalidEscape, 0)), "{text}");
        }
    }

    #[test]
    fn half_a_surrogate_pair_is_a_fault_at_the_first_escape() {
        for text in [
            r"\uDC00",
            r"\uDFFF\uD800",
            r"\uD800x",
            r#"\uD800""#,
            r"\uD800\n",
            r"\uD800\n\uDC00",
            r"\uD800\\uDC00",
            r"\uD800 \uDC00",
            r"\uD800\uD800\uDC00",
            r"\uD800\u0041",
            r"\uDBFF\uE000",
            r"\uD800\uDC0x",
        ] {
            assert_eq!(read(text, 0), Err(Fault::new(FaultKind::LoneSurrogate, 0)), "{text}");
        }
    }

    #[test]
    fn a_text_that_stops_in_an_escape_ends_too_early() {
        let complete = r"\uD834\uDD1E";
        for length in (1..complete.len()).filter(|length| *length != 6) {
            let (text, _) = complete.split_at(length);
            assert_eq!(read(text, 0), Err(Fault::new(FaultKind::End(Expected::Escape), length)), "{text}");
        }
        assert_eq!(read(r"\uD834", 0), Err(Fault::new(FaultKind::End(Expected::Escape), 6)));
    }
}
