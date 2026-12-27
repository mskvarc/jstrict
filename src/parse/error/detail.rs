//! What a parse error knows about its fault.

use crate::{
    kind::Container,
    location::Location,
    parse::{
        ParseErrorKind,
        expected::Expected,
        fault::{Fault, FaultKind},
        limits::Limits,
    },
};
use alloc::{boxed::Box, string::String};

/// The most bytes from the start of a fault that the message is made of. An escape such as `\u123` with a character of
/// four bytes after it takes 9, and the rest is for a word.
const LONGEST: usize = 40;

/// What is wrong with a text, and everything that the message mentions.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Detail {
    /// The text ends too early.
    UnexpectedEnd {
        /// What has to follow.
        expected: Expected,
        /// The innermost open container, and where it starts.
        container: Option<(Container, Location)>,
    },
    /// A character is where it isn't allowed.
    UnexpectedCharacter {
        /// What could be there.
        expected: Expected,
        /// The character.
        found: char,
        /// What the message adds.
        note: Note,
    },
    /// Some bytes don't form a character.
    InvalidUtf8 {
        /// The bytes.
        bytes: Box<[u8]>,
    },
    /// A backslash doesn't start a valid escape.
    InvalidEscape {
        /// The text from the backslash up to and including the wrong character.
        escape: Box<str>,
    },
    /// An escape is only one half of a surrogate pair.
    LoneSurrogate {
        /// The escape.
        escape: Box<str>,
    },
    /// An object has a key twice.
    DuplicateKey {
        /// The key.
        key: Box<str>,
        /// Where it occurs first.
        first: Location,
    },
    /// The nesting is too deep.
    DepthLimit {
        /// How many levels are allowed.
        levels: usize,
    },
    /// The text has too many values.
    ValueLimit {
        /// How many are allowed.
        values: usize,
    },
    /// The text is too long.
    InputTooLarge {
        /// How many bytes are allowed.
        longest: u32,
    },
    /// There isn't enough memory for what's in the text.
    NoMemory,
}

/// A hint in the message for somebody who has written something other than JSON.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Note {
    /// Nothing.
    None,
    /// The character starts a string in another language, or it's one of the typographic quotes that some programs put
    /// in the place of straight ones.
    Quote,
    /// The character starts a comment in another language.
    Comment,
    /// The character starts a number in another language.
    Number,
    /// There's a word where a value has to be.
    Word {
        /// The literal that it's meant as, or `None` for any other word. The error doesn't keep such a word, because it
        /// can be a string without its quotes, and so a secret that would end up in a log.
        literal: Option<ForeignLiteral>,
        /// Where in the word the character is.
        at: InWord,
    },
}

/// A literal the way another language writes it, or with different capitals.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ForeignLiteral {
    /// The word exactly as it is in the text.
    pub(super) word: Box<str>,
    /// The JSON literal that somebody who writes this most likely wants.
    pub(super) meant: &'static str,
}

impl ForeignLiteral {
    /// Returns the literal that `word` is meant as, or `None` if it isn't one.
    fn of(word: String) -> Option<ForeignLiteral> {
        let names = [
            ("true", "true"),
            ("false", "false"),
            ("null", "null"),
            ("nil", "null"),
            ("none", "null"),
            ("undefined", "null"),
            ("nan", "null"),
            ("infinity", "null"),
        ];
        let (_, meant) = names.into_iter().find(|(name, _)| name.eq_ignore_ascii_case(&word))?;
        Some(ForeignLiteral { word: word.into(), meant })
    }
}

/// Where in a word the character is that can't be right.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InWord {
    /// It's the first one.
    First,
    /// It's a later one, after the first letters of a literal.
    Later,
    /// It's the one after the word, and the word is the start of a literal.
    Behind,
}

impl Detail {
    /// Describes `fault` in a text that has `before` in front of its offset and `rest` from there on. Also returns the
    /// number of bytes that the fault covers.
    pub(super) fn of(fault: Fault, before: &str, rest: &[u8], limits: Limits) -> (Detail, usize) {
        let rest = rest.get(..LONGEST).unwrap_or(rest);
        let (text, invalid) = rest.utf8_chunks().next().map_or(("", &[][..]), |chunk| (chunk.valid(), chunk.invalid()));
        let up_to = |length: usize| Box::from(text.get(..length).unwrap_or(text));
        match fault.kind {
            FaultKind::End(expected) => (Detail::end(expected), 0),
            FaultKind::Character(expected) => match text.chars().next() {
                Some(found) => {
                    let note = Note::of(expected, before, text);
                    (Detail::UnexpectedCharacter { expected, found, note }, found.len_utf8())
                }
                None => (Detail::end(expected), 0),
            },
            FaultKind::InvalidUtf8 => (Detail::InvalidUtf8 { bytes: invalid.into() }, invalid.len()),
            FaultKind::InvalidEscape => {
                let length = invalid_escape(text);
                (Detail::InvalidEscape { escape: up_to(length) }, length)
            }
            FaultKind::LoneSurrogate => {
                let length = "\\uD800".len();
                (Detail::LoneSurrogate { escape: up_to(length) }, length)
            }
            FaultKind::DepthLimit => {
                debug_assert!(limits.max_depth.is_some(), "a parse without a limit of depth has come to one");
                let levels = limits.max_depth.unwrap_or_default();
                (Detail::DepthLimit { levels }, 1)
            }
            FaultKind::ValueLimit => {
                debug_assert!(limits.max_values.is_some(), "a parse without a limit of values has come to one");
                let values = limits.max_values.unwrap_or_default();
                (Detail::ValueLimit { values }, 1)
            }
            FaultKind::TooLarge => (Detail::InputTooLarge { longest: limits.longest }, 0),
            FaultKind::NoMemory => (Detail::NoMemory, 0),
        }
    }

    /// Returns the detail of a text that ends where `expected` has to be, outside of any container.
    fn end(expected: Expected) -> Detail {
        Detail::UnexpectedEnd { expected, container: None }
    }

    /// Returns the kind of an error with this detail.
    pub(super) fn kind(&self) -> ParseErrorKind {
        match self {
            Detail::UnexpectedEnd { .. } => ParseErrorKind::UnexpectedEnd,
            Detail::UnexpectedCharacter { .. } => ParseErrorKind::UnexpectedCharacter,
            Detail::InvalidUtf8 { .. } => ParseErrorKind::InvalidUtf8,
            Detail::InvalidEscape { .. } => ParseErrorKind::InvalidEscape,
            Detail::LoneSurrogate { .. } => ParseErrorKind::LoneSurrogate,
            Detail::DuplicateKey { .. } => ParseErrorKind::DuplicateKey,
            Detail::DepthLimit { .. } => ParseErrorKind::DepthLimit,
            Detail::ValueLimit { .. } => ParseErrorKind::ValueLimit,
            Detail::InputTooLarge { .. } | Detail::NoMemory => ParseErrorKind::InputTooLarge,
        }
    }
}

/// Returns the length of the escape at the start of `text`, up to and including the character that's wrong in it.
fn invalid_escape(text: &str) -> usize {
    let right = match text.strip_prefix("\\u") {
        Some(digits) => 2 + digits.bytes().take_while(u8::is_ascii_hexdigit).count(),
        None => 1,
    };
    let wrong = text.get(right..).and_then(|wrong| wrong.chars().next());
    right + wrong.map_or(0, char::len_utf8)
}

impl Note {
    /// Returns the note for a text that has `rest` where `expected` has to be, and `before` in front of it.
    fn of(expected: Expected, before: &str, rest: &str) -> Note {
        let is_value = match expected {
            Expected::Value | Expected::FirstItem | Expected::Item | Expected::MemberValue => true,
            // The first letters belong to a literal, and they are part of the word too.
            Expected::Null | Expected::True | Expected::False => return Note::word(before, rest),
            Expected::NextItem
            | Expected::FirstKey
            | Expected::Key
            | Expected::Colon
            | Expected::NextMember
            | Expected::End
            | Expected::Digit
            | Expected::LoneZero
            | Expected::StringCharacter
            | Expected::Escape => false,
        };
        let mut characters = rest.chars();
        match (characters.next(), characters.next()) {
            _ if expected == Expected::StringCharacter => Note::None,
            (Some('\'' | '`' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}'), _) => Note::Quote,
            (Some('#'), _) | (Some('/'), Some('/' | '*')) => Note::Comment,
            (Some('+' | '.'), _) if is_value => Note::Number,
            (Some(first), _) if is_value && first.is_alphabetic() => Note::word(before, rest),
            (Some(_) | None, _) => Note::None,
        }
    }

    /// Returns the note for the word that starts with the letters at the end of `before` and continues in `rest`.
    fn word(before: &str, rest: &str) -> Note {
        let is_end = |character: char| !character.is_alphanumeric() && character != '_';
        let start = before.rsplit(is_end).next().unwrap_or_default();
        let end = rest.split(is_end).next().unwrap_or_default();
        Note::Word {
            literal: ForeignLiteral::of([start, end].concat()),
            at: match (start, end) {
                ("", _) => InWord::First,
                (_, "") => InWord::Behind,
                (_, _) => InWord::Later,
            },
        }
    }
}
