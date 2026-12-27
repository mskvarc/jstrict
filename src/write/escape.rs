//! Writes a single string as JSON.

use crate::scan::{stop_in_block, stops_in_blocks};
use core::{fmt, iter};

/// The escapes of the characters below U+0020 (RFC 8785 section 3.2.2.2).
#[rustfmt::skip]
const CONTROLS: [&str; 0x20] = [
    r"\u0000", r"\u0001", r"\u0002", r"\u0003", r"\u0004", r"\u0005", r"\u0006", r"\u0007",
    r"\b",     r"\t",     r"\n",     r"\u000b", r"\f",     r"\r",     r"\u000e", r"\u000f",
    r"\u0010", r"\u0011", r"\u0012", r"\u0013", r"\u0014", r"\u0015", r"\u0016", r"\u0017",
    r"\u0018", r"\u0019", r"\u001a", r"\u001b", r"\u001c", r"\u001d", r"\u001e", r"\u001f",
];

/// The escape of the quotation mark.
const QUOTE: &str = r#"\""#;

/// The escape of the backslash.
const SOLIDUS: &str = r"\\";

/// The escape of `byte`, or `None` if a string can hold it as it is.
fn escape(byte: u8) -> Option<&'static str> {
    match byte {
        b'"' => Some(QUOTE),
        b'\\' => Some(SOLIDUS),
        other => CONTROLS.get(usize::from(other)).copied(),
    }
}

/// What gets written for each byte: its escape, or the byte itself if a string can hold it as it is.
///
/// So looking up a byte that needs no escape writes what the text has, and a character of several bytes stays in one
/// piece.
pub(crate) static ESCAPES: [Escape; 256] = {
    let mut escapes = [Escape { word: 0 }; 256];
    let (mut slots, mut controls, mut byte) = (escapes.as_mut_slice(), CONTROLS.as_slice(), 0_u8);
    while let Some((slot, behind)) = slots.split_first_mut() {
        *slot = if let Some((control, others)) = controls.split_first() {
            controls = others;
            Escape::new(control)
        } else if byte == b'"' {
            Escape::new(QUOTE)
        } else if byte == b'\\' {
            Escape::new(SOLIDUS)
        } else {
            Escape::itself(byte)
        };
        slots = behind;
        byte = byte.wrapping_add(1);
    }
    escapes
};

/// What a string has for one byte, as the eight bytes that are written for it however long it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Escape {
    /// The text with its first byte lowest, and its length in the highest byte.
    word: u64,
}

impl Escape {
    /// The escape with this text, which has either two or six bytes.
    const fn new(text: &str) -> Escape {
        let bytes = match *text.as_bytes() {
            [solidus, letter] => [solidus, letter, 0, 0, 0, 0, 0, 2],
            [solidus, u, first, second, third, fourth] => [solidus, u, first, second, third, fourth, 0, 6],
            _ => [0; 8],
        };
        Escape {
            word: u64::from_le_bytes(bytes),
        }
    }

    /// The byte as it is.
    const fn itself(byte: u8) -> Escape {
        Escape {
            word: u64::from_le_bytes([byte, 0, 0, 0, 0, 0, 0, 1]),
        }
    }

    /// The bytes of the text, followed by others that mean nothing.
    #[inline]
    pub(crate) fn bytes(self) -> [u8; 8] {
        self.word.to_le_bytes()
    }

    /// How many bytes the text has.
    #[inline]
    pub(crate) fn length(self) -> usize {
        let [.., length] = self.bytes();
        usize::from(length)
    }
}

/// What goes between the quotation marks when `text` is written as a JSON string, in pieces: the escapes, and the parts
/// between them.
pub(crate) fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    iter::from_fn(move || {
        if let Some(escape) = escape(*rest.as_bytes().first()?) {
            rest = rest.get(1..)?;
            return Some(escape);
        }
        let (piece, behind) = split_at_character(rest, plain(rest.as_bytes()))?;
        rest = behind;
        Some(piece)
    })
}

/// Splits `text` at the byte `at`, or after the character that this byte belongs to. The first part has at least one
/// character. `None` if there isn't one.
///
/// [`plain`] always returns a position between two characters. Suppose a kernel of `scan` were wrong and returned one
/// inside of a character, or the start of a text that needs no escape there. The string would still be written to its
/// end.
fn split_at_character(text: &str, at: usize) -> Option<(&str, &str)> {
    (at.clamp(1, text.len().max(1))..=text.len()).find_map(|at| text.split_at_checked(at))
}

/// How many bytes come before the first one that needs an escape.
///
/// It's out of line so that the compiler has all of its registers for the search.
#[inline(never)]
pub(crate) fn plain(text: &[u8]) -> usize {
    let (blocks, _) = text.as_chunks::<16>().0.as_chunks();
    let mut start = 64 * blocks.iter().take_while(|blocks| stops_in_blocks(blocks).is_none()).count();
    let (blocks, rest) = text.get(start..).unwrap_or_default().as_chunks();
    for block in blocks {
        if let Some(stop) = stop_in_block(block) {
            return start + stop;
        }
        start += 16;
    }
    let stop = rest.iter().position(|&byte| escape(byte).is_some());
    start + stop.unwrap_or(rest.len())
}

/// Writes `text` as a JSON string.
pub(crate) fn write_quoted(text: &str, out: &mut dyn fmt::Write) -> fmt::Result {
    out.write_str("\"")?;
    for piece in pieces(text) {
        out.write_str(piece)?;
    }
    out.write_str("\"")
}

/// Formats the text as a JSON string with quotes and escapes, for `Display`.
///
/// Use it if you put JSON together from pieces of text. The escapes are those of RFC 8785 section 3.2.2.2, which
/// everything in the crate uses: `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, and `\u00xx` for the other characters below
/// U+0020. Everything else is written as it is. That includes `</script>`, which ends a script if you embed the JSON in
/// HTML.
///
/// ```
/// use jstrict::quoted;
///
/// let name = "the \"roof\"\n";
/// assert_eq!(
///     format!("{{\"name\":{}}}", quoted(name)),
///     r#"{"name":"the \"roof\"\n"}"#
/// );
/// ```
#[must_use]
pub fn quoted(text: &str) -> Quoted<'_> {
    Quoted { text }
}

/// A text that `Display` writes as a JSON string. You get it from [`quoted`]. The flags of `Display` have no effect.
///
/// ```
/// use jstrict::quoted;
///
/// let mut line = quoted("id").to_string();
/// line.push(':');
/// assert_eq!(line, r#""id":"#);
/// ```
#[derive(Clone, Debug)]
pub struct Quoted<'a> {
    /// The text without quotes and escapes.
    text: &'a str,
}

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_quoted(self.text, f)
    }
}

#[cfg(test)]
mod tests {
    use crate::write::escape::{pieces, split_at_character};
    use alloc::vec::Vec;

    #[test]
    fn the_pieces_of_a_string_are_its_escapes_and_what_is_between_them() {
        let pieces = |text| pieces(text).collect::<Vec<_>>();
        assert_eq!(pieces(""), [""; 0]);
        assert_eq!(pieces("abcdefghijklmnopqrstuvwxyz"), ["abcdefghijklmnopqrstuvwxyz"]);
        assert_eq!(pieces("a\"\"b/\u{7f}\\"), ["a", r#"\""#, r#"\""#, "b/\u{7f}", r"\\"]);
        assert_eq!(
            pieces("\u{e9}bcdefghijklmnopqrs\0\u{1f}\u{8}"),
            ["\u{e9}bcdefghijklmnopqrs", r"\u0000", r"\u001f", r"\b"]
        );
    }

    #[test]
    fn a_text_is_split_behind_a_whole_character_at_any_byte() {
        let text = "\u{a2}b\u{1f600}";
        let splits: Vec<_> = (0..=9).map(|at| split_at_character(text, at)).collect();
        let (first, second, last) = (("\u{a2}", "b\u{1f600}"), ("\u{a2}b", "\u{1f600}"), (text, ""));
        let expected = [first, first, first, second, last, last, last, last, last, last];
        assert_eq!(splits, expected.map(Some));
        assert_eq!(split_at_character("", 0), None);
    }
}
