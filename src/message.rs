//! The parts of a message that several errors share.
//!
//! A message only shows the start of a long key or number, and its length, so it doesn't grow with a text from somebody
//! else. The error itself has all of it.

use crate::location::Location;
use alloc::string::ToString;
use core::fmt;

/// The most characters of a text that a message shows.
const LONGEST: usize = 100;

/// Returns the start of `text` that a message shows, or `None` if it shows the whole text.
pub(crate) fn start_of(text: &str) -> Option<&str> {
    let (end, _) = text.char_indices().nth(LONGEST)?;
    text.get(..end)
}

/// A key, as a message shows it after the word `key`.
pub(crate) struct ShownKey<'a>(pub(crate) &'a str);

impl fmt::Display for ShownKey<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = self.0;
        match start_of(key) {
            Some(start) => write!(f, "of {length} bytes, which starts with {start:?}", length = key.len()),
            None => write!(f, "{key:?}"),
        }
    }
}

/// A text of the caller, as a message shows it on its own.
pub(crate) struct ShownText<'a>(pub(crate) &'a str);

impl fmt::Display for ShownText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if start_of(self.0).is_some() { "a text " } else { "" })?;
        fmt::Display::fmt(&ShownKey(self.0), f)
    }
}

/// The text of a number, as a message shows it after the words `the number`.
pub(crate) struct ShownNumber<'a>(pub(crate) &'a str);

impl fmt::Display for ShownNumber<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let number = self.0;
        match start_of(number) {
            Some(start) => write!(f, "of {length} characters that starts with {start}", length = number.len()),
            None => f.write_str(number),
        }
    }
}

/// The text of a number in a message that doesn't say `the number` itself. If only the start is shown, this adds the
/// words.
pub(crate) struct LoneNumber<'a>(pub(crate) &'a str);

impl fmt::Display for LoneNumber<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if start_of(self.0).is_some() { "the number " } else { "" })?;
        fmt::Display::fmt(&ShownNumber(self.0), f)
    }
}

/// Ends the message of an error with its location, and for a duplicate key also with the location of the first one.
/// `{:#}` writes neither.
pub(crate) fn write_location(f: &mut fmt::Formatter<'_>, location: Option<Location>, first_key: Option<Location>) -> fmt::Result {
    if f.alternate() {
        return Ok(());
    }
    if let Some(location) = location {
        write!(f, " at {location}")?;
    }
    match first_key {
        Some(first) => write!(f, ", first at {first}"),
        None => Ok(()),
    }
}

/// Writes the `Debug` of an error as its kind and its message, because that's what `unwrap` prints, and a `main` that
/// returns the error.
pub(crate) fn write_debug(f: &mut fmt::Formatter<'_>, kind: impl fmt::Debug, error: &impl fmt::Display) -> fmt::Result {
    write!(f, "{kind:?}({message:?})", message = error.to_string())
}

#[cfg(test)]
mod tests {
    use crate::message::{LoneNumber, ShownKey, ShownNumber, ShownText, start_of};
    use alloc::{format, string::ToString};

    #[test]
    fn a_text_is_cut_behind_a_hundred_characters() {
        for (character, length) in [("a", 1), ("\u{e9}", 2)] {
            assert_eq!(start_of(&character.repeat(100)), None);
            assert_eq!(start_of(&character.repeat(101)).map(str::len), Some(100 * length));
        }
    }

    #[test]
    fn a_long_key_and_a_long_number_are_shown_by_their_start() {
        assert_eq!(ShownKey("a\n").to_string(), r#""a\n""#);
        let key = "\u{e9}".repeat(1_000);
        assert_eq!(
            ShownKey(&key).to_string(),
            ["of 2000 bytes, which starts with \"", &"\u{e9}".repeat(100), "\""].concat()
        );
        assert_eq!(
            (ShownNumber("1.50").to_string(), LoneNumber("1.50").to_string()),
            ("1.50".into(), "1.50".into())
        );
        let number = "7".repeat(5_000);
        let shown = ShownNumber(&number).to_string();
        assert_eq!(shown, ["of 5000 characters that starts with ", &"7".repeat(100)].concat());
        assert_eq!(LoneNumber(&number).to_string(), ["the number ", &shown].concat());
    }

    #[test]
    fn a_text_of_the_caller_is_shown_whole_or_by_its_start() {
        assert_eq!(ShownText("a\tb").to_string(), r#""a\tb""#);
        let start = format!("a text of 101 bytes, which starts with {:?}", "a".repeat(100));
        assert_eq!(ShownText(&"a".repeat(101)).to_string(), start);
    }
}
