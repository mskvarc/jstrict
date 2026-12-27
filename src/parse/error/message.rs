//! The message of a parse error, without its location.

use crate::{
    message::ShownKey,
    parse::{
        error::detail::{Detail, ForeignLiteral, InWord, Note},
        expected::Expected,
    },
};
use core::fmt;

/// Writes a character in a form that shows the reader which one it is.
fn write_character(f: &mut fmt::Formatter<'_>, character: char) -> fmt::Result {
    match character {
        '\'' => f.write_str("a single quote"),
        '\n' | '\r' => f.write_str("a line break"),
        '\u{feff}' => f.write_str("a byte order mark"),
        other => write!(f, "{other:?}"),
    }
}

/// Writes that `escape` isn't a valid escape. Its last character is the wrong one.
fn write_invalid_escape(f: &mut fmt::Formatter<'_>, escape: &str) -> fmt::Result {
    let mut right = escape.chars();
    let wrong = right.next_back().unwrap_or_default();
    let right = right.as_str();
    if right.len() > 1 {
        write!(f, "escape {right} needs four hexadecimal digits, found ")?;
        return write_character(f, wrong);
    }
    f.write_str("unknown escape \\")?;
    match wrong {
        '\'' => f.write_str("'")?,
        // A character that would move or hide the text around it has a longer `escape_debug`. It goes to the arm below,
        // which names it or writes it as a Rust escape.
        other if other.escape_debug().len() == 1 => write!(f, "{other}")?,
        other => {
            f.write_str(" followed by ")?;
            write_character(f, other)?;
        }
    }
    f.write_str(" (a backslash itself is written \\\\)")
}

/// Writes that the character `found` is where `expected` has to be.
fn write_unexpected(f: &mut fmt::Formatter<'_>, expected: Expected, found: char, note: &Note) -> fmt::Result {
    match (expected, found) {
        (Expected::StringCharacter, '\n' | '\r') => {
            return write!(f, "expected {expected}, found a line break (in a string it is written \\n)");
        }
        (Expected::StringCharacter, '\t') => return f.write_str("expected the escape \\t, found a tab in a string"),
        (Expected::StringCharacter, control) => {
            let code = u32::from(control);
            return write!(f, "expected the escape \\u{code:04x}, found the control character itself in a string");
        }
        (_, _) => {}
    }
    if let Note::Word { literal, at } = note {
        f.write_str("found ")?;
        // The error has the location of the character. A reader who looks there doesn't see where the word starts.
        match at {
            InWord::First => {}
            InWord::Later => write!(f, "{found:?} in ")?,
            InWord::Behind => {
                write_character(f, found)?;
                f.write_str(" after ")?;
            }
        }
        return match literal {
            Some(ForeignLiteral { word, meant }) => write!(f, "the word `{word}` (in JSON it is {meant})"),
            None => f.write_str("a word, which is no JSON value"),
        };
    }
    write!(f, "expected {expected}, found ")?;
    write_character(f, found)?;
    f.write_str(match note {
        Note::None | Note::Word { .. } => "",
        Note::Quote => " (a string has straight double quotes)",
        Note::Comment => " (JSON has no comments)",
        Note::Number => " (a number starts with a digit or a minus)",
    })
}

impl Detail {
    /// Writes the message without anything that stands in the text.
    pub(super) fn write_redacted(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Any other character can stand in a string.
            Detail::UnexpectedCharacter {
                expected: Expected::StringCharacter,
                ..
            } => f.write_str("found a control character in a string"),
            Detail::UnexpectedCharacter { expected, .. } => write!(f, "expected {expected}, found another character"),
            Detail::InvalidUtf8 { .. } => f.write_str("expected UTF-8, found other bytes"),
            Detail::InvalidEscape { .. } => f.write_str("an escape that JSON does not have"),
            Detail::LoneSurrogate { .. } => f.write_str("an escape for half of a surrogate pair"),
            Detail::DuplicateKey { .. } => f.write_str("duplicate key"),
            Detail::UnexpectedEnd { .. } | Detail::DepthLimit { .. } | Detail::ValueLimit { .. } | Detail::InputTooLarge { .. } | Detail::NoMemory => {
                fmt::Display::fmt(self, f)
            }
        }
    }
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Detail::UnexpectedEnd { expected, .. } => write!(f, "expected {expected}, found the end of the text"),
            Detail::UnexpectedCharacter { expected, found, note } => write_unexpected(f, *expected, *found, note),
            Detail::InvalidUtf8 { bytes } => {
                f.write_str("expected UTF-8, found the byte")?;
                f.write_str(if bytes.len() == 1 { "" } else { "s" })?;
                bytes.iter().try_for_each(|byte| write!(f, " 0x{byte:02X}"))
            }
            Detail::InvalidEscape { escape } => write_invalid_escape(f, escape),
            Detail::LoneSurrogate { escape } => {
                f.write_str(escape)?;
                // The second digit is 8 to B in the first half of a pair, and C to F in the second half (Unicode Standard
                // section 3.8).
                let second_digit = escape.chars().nth(3).and_then(|digit| digit.to_digit(16));
                f.write_str(if second_digit < Some(0xc) {
                    " is the first half of a surrogate pair, and the second half does not follow"
                } else {
                    " is the second half of a surrogate pair, and the first half does not stand before it"
                })
            }
            Detail::DuplicateKey { key, .. } => write!(f, "duplicate key {}", ShownKey(key)),
            Detail::DepthLimit { levels: 1 } => f.write_str("nesting deeper than 1 level"),
            Detail::DepthLimit { levels } => write!(f, "nesting deeper than {levels} levels"),
            Detail::ValueLimit { values: 1 } => f.write_str("a text with more than 1 value"),
            Detail::ValueLimit { values } => write!(f, "a text with more than {values} values"),
            Detail::InputTooLarge { longest } => write!(f, "a text longer than {longest} bytes"),
            Detail::NoMemory => f.write_str("not enough memory for the text"),
        }
    }
}
