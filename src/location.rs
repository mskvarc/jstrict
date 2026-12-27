//! A location in a source, the way a person would name it.
//!
//! [`Location::path_in`] is in `parse::path`, because it reads the text again.

use crate::span::Span;
use core::fmt;

/// Where something is in a source: its line and column, and its bytes as a [`Span`].
///
/// Lines and columns start at 1. A column counts characters, meaning Unicode scalar values. A tab counts as one
/// character, while many editors count up to the next tab stop. Only a line feed ends a line. So the text after a
/// carriage return and a line feed is on the next line, and a carriage return alone counts as a character.
///
/// Every error that knows its location has one of these, and [`ValueRef::location`](crate::ValueRef::location) returns
/// that of a value. `Display` writes `line 3, column 5`. An error message ends with its location. If you want to show
/// the location somewhere else, `{error:#}` writes the message without it. For an answer to another program,
/// [`path_in`](Location::path_in) returns the path as a JSON Pointer.
///
/// ```
/// use jstrict::Value;
///
/// if let Err(error) = Value::parse("{\n  \"port\": 80,\n}") {
///     let at = error.location();
///     assert_eq!((at.line(), at.column()), (3, 1));
///     assert_eq!(at.to_string(), "line 3, column 1");
///     assert_eq!(at.span().start(), 16);
///
///     let line = format!("config.json:{}:{}: {error:#}", at.line(), at.column());
///     assert_eq!(
///         line,
///         "config.json:3:1: expected a key in double quotes after ',', found '}'"
///     );
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    /// Its bytes in the source.
    span: Span,
    /// The line of the first byte, counted from 1.
    line: usize,
    /// The column of the first byte in characters, counted from 1.
    column: usize,
}

/// What comes before a position in a text, as far as the line and column depend on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Passed {
    /// The number of lines that have ended.
    pub(crate) lines: usize,
    /// The number of characters since then.
    pub(crate) characters: usize,
}

impl Passed {
    /// What comes before the end of `text`, which starts at this position.
    ///
    /// A character counts at its first byte. So a text can be cut anywhere, and its parts still add up to the whole.
    pub(crate) fn and(self, text: &[u8]) -> Passed {
        let ends_a_line = |byte: u8| byte == b'\n';
        let starts_a_character = |byte: u8| byte & 0b1100_0000 != 0b1000_0000;
        let lines = count(text, ends_a_line);
        if lines == 0 {
            // Without this case, the search for the last line feed would read all of a long line byte by byte.
            return Passed {
                lines: self.lines,
                characters: self.characters + count(text, starts_a_character),
            };
        }
        let line = text.rsplit(|&byte| ends_a_line(byte)).next().unwrap_or_default();
        Passed {
            lines: self.lines + lines,
            characters: count(line, starts_a_character),
        }
    }
}

/// How many bytes of `text` are `wanted`.
///
/// The count of a block fits into one byte, so the compiler can count in as many bytes at once as a register holds.
fn count(text: &[u8], wanted: impl Fn(u8) -> bool) -> usize {
    let blocks = text.chunks(64);
    let in_block = |block: &[u8]| block.iter().map(|&byte| u8::from(wanted(byte))).sum::<u8>();
    blocks.map(|block| usize::from(in_block(block))).sum()
}

impl Location {
    /// The location of `span` in `source`, which has to start between two characters.
    ///
    /// It reads `source` up to that start.
    pub(crate) fn new(source: &str, span: Span) -> Location {
        let source = source.as_bytes();
        Location::behind(Passed::default().and(source.get(..span.start()).unwrap_or(source)), span)
    }

    /// The location of `span` in a source, with `passed` before it.
    pub(crate) fn behind(passed: Passed, span: Span) -> Location {
        Location {
            span,
            line: passed.lines + 1,
            column: passed.characters + 1,
        }
    }

    /// Returns the line, counted from 1.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[\n  7\n]")?;
    /// let item = doc
    ///     .root()
    ///     .as_array()
    ///     .and_then(|array| array.iter().next()?.location());
    /// assert_eq!(item.map(|at| at.line()), Some(2));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn line(self) -> usize {
        self.line
    }

    /// Returns the column in characters, counted from 1.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[\n  7\n]")?;
    /// let item = doc
    ///     .root()
    ///     .as_array()
    ///     .and_then(|array| array.iter().next()?.location());
    /// assert_eq!(item.map(|at| at.column()), Some(3));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn column(self) -> usize {
        self.column
    }

    /// Returns the same location as byte offsets.
    ///
    /// ```
    /// use jstrict::Value;
    ///
    /// if let Err(error) = Value::parse("[1, 2, x]") {
    ///     assert_eq!(error.location().span().range(), 7..8);
    /// }
    /// ```
    #[must_use]
    pub fn span(self) -> Span {
        self.span
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {line}, column {column}", line = self.line, column = self.column)
    }
}

#[cfg(test)]
mod tests {
    use crate::{location::Location, span::Span};
    use alloc::string::ToString;

    /// The line and column of the byte at `start` of `source`.
    fn line_and_column(source: &str, start: usize) -> (usize, usize) {
        let location = Location::new(source, Span::new(start, start));
        (location.line(), location.column())
    }

    #[test]
    fn lines_and_columns_start_at_1() {
        assert_eq!(line_and_column("", 0), (1, 1));
        assert_eq!(line_and_column("[]", 1), (1, 2));
    }

    #[test]
    fn a_line_feed_ends_a_line_and_belongs_to_it() {
        assert_eq!(line_and_column("[\n1]", 1), (1, 2));
        assert_eq!(line_and_column("[\n1]", 2), (2, 1));
        assert_eq!(line_and_column("[\r\n1]", 3), (2, 1));
        assert_eq!(line_and_column("[\r1]", 2), (1, 3));
    }

    #[test]
    fn a_column_counts_characters_and_not_bytes() {
        // "é" has 2 bytes and "𝄞" has 4.
        assert_eq!(line_and_column("[\"é𝄞\" x", 10), (1, 7));
    }

    #[test]
    fn a_location_reads_as_the_end_of_a_message() {
        let location = Location::new("{\n  \"a\"", Span::new(4, 7));
        assert_eq!(location.to_string(), "line 2, column 3");
        assert_eq!(location.span().range(), 4..7);
    }
}
