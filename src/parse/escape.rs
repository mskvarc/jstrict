//! Decodes strings with an escape (RFC 8259 section 7).
//!
//! Most strings don't have one, so this code can afford to work with offsets and check every one of them.

use crate::{
    document::Decoded,
    parse::{
        expected::Expected,
        fault::{Fault, FaultKind},
        source::{Byte, Source},
    },
    scan::baseline,
};

/// Reads the string whose first character is at `start` and whose first escape, or first fault, is at `stop`. Adds its
/// text to `decoded`, and returns the number it has there and the offset after its closing quotation mark.
#[cold]
#[inline(never)]
pub(super) fn decode<'a>(source: Source<'a>, start: usize, stop: Byte<'a>, decoded: &mut Decoded) -> Result<(u32, usize), Fault> {
    let mut plain = start;
    let mut stop = stop;
    loop {
        let end = source.offset(stop.place());
        let run = source.part(plain..end).ok_or_else(|| source.unexpected_at(Expected::StringCharacter, end))?;
        decoded.push_str(run).map_err(|_| Fault::no_memory(end))?;
        match stop.value() {
            b'"' => {
                let string = decoded.finish().map_err(|_| Fault::no_memory(end))?;
                return Ok((string, end + 1));
            }
            b'\\' => {
                let (character, behind) = escape(source, end)?;
                decoded.push(character).map_err(|_| Fault::no_memory(end))?;
                plain = behind;
                stop = source.place(behind).string_end(baseline());
            }
            _ => return Err(source.unexpected_at(Expected::StringCharacter, end)),
        }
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
        source::Source,
    };
    use alloc::format;

    /// The character of the escape at `start` of `text`, and the offset behind it.
    fn read(text: &str, start: usize) -> Result<(char, usize), Fault> {
        escape(Source::new(&Padded::copy(text).unwrap().lend()), start)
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
