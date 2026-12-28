//! The string of a value.

use crate::{inline_text::InlineText, memory::NoMemory};
use alloc::{borrow::Cow, boxed::Box, string::String};
use core::{borrow::Borrow, fmt, hash, ops::Deref};

/// The text of a JSON string or a key, without quotes and escapes.
///
/// It dereferences to `str`, and compares, orders and hashes like one. You can't change a `Str` in place, so make a new
/// one instead. Wherever a parameter takes a `Str`, you can also pass a `&str` or a `String`.
///
/// `Display` and `Debug` are those of `str`, with all their flags, so `Display` writes the raw text. To write it as
/// JSON, use [`quoted`](crate::quoted).
///
/// ```
/// use jstrict::{Str, Value};
///
/// let name = Str::from("Ada");
/// assert_eq!(name, "Ada");
/// assert_eq!(name.len(), 3);
/// assert_eq!(Value::from(name).to_string(), r#""Ada""#);
/// ```
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Str {
    /// The text.
    text: InlineText,
}

impl Str {
    /// The string whose text is `text`.
    #[inline]
    pub(crate) fn of_text(text: InlineText) -> Str {
        Str { text }
    }

    /// Returns the string as one that lives on its own. If it's small against the block that it would keep alive, that's
    /// a copy.
    #[inline]
    pub(crate) fn settle(self) -> Str {
        if self.text.is_small() { Str::from(self.as_str()) } else { self }
    }

    /// Makes a copy with an allocation of its own, as [`InlineText::leave_block`] does.
    pub(super) fn leave_block(&mut self) -> Result<(), NoMemory> {
        self.text.leave_block()
    }

    /// Returns the text as it's stored.
    #[inline]
    pub(crate) fn text(&self) -> &InlineText {
        &self.text
    }

    /// Returns the text as a `str`.
    ///
    /// ```
    /// use jstrict::Str;
    ///
    /// let name = Str::from("Ada");
    /// assert_eq!(name.as_str(), "Ada");
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.text.as_str()
    }
}

impl Deref for Str {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for Str {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for Str {
    fn as_ref(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl Borrow<str> for Str {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl hash::Hash for Str {
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Display for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl fmt::Debug for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl From<&str> for Str {
    fn from(text: &str) -> Str {
        Str { text: text.into() }
    }
}

impl From<&Str> for Str {
    fn from(text: &Str) -> Str {
        text.clone()
    }
}

impl From<&String> for Str {
    fn from(text: &String) -> Str {
        Str::from(text.as_str())
    }
}

impl From<String> for Str {
    fn from(text: String) -> Str {
        Str { text: text.into() }
    }
}

impl From<Box<str>> for Str {
    fn from(text: Box<str>) -> Str {
        Str { text: text.into() }
    }
}

impl From<Cow<'_, str>> for Str {
    fn from(text: Cow<'_, str>) -> Str {
        match text {
            Cow::Borrowed(text) => Str::from(text),
            Cow::Owned(text) => Str::from(text),
        }
    }
}

impl From<char> for Str {
    fn from(character: char) -> Str {
        Str::from(&*character.encode_utf8(&mut [0; 4]))
    }
}

impl From<Str> for String {
    fn from(text: Str) -> String {
        text.text.into()
    }
}

/// `==` between a [`Str`] and another type of text, in both directions.
macro_rules! compares_with {
    ($($text:ty)*) => {$(
        impl PartialEq<$text> for Str {
            fn eq(&self, other: &$text) -> bool {
                let other: &str = other.as_ref();
                self.as_str() == other
            }
        }

        impl PartialEq<Str> for $text {
            fn eq(&self, other: &Str) -> bool {
                other == self
            }
        }
    )*};
}

compares_with!(str &str String);

#[cfg(test)]
mod tests {
    use crate::value::Str;
    use alloc::{borrow::Cow, collections::BTreeMap, format, string::String};
    use core::hash::BuildHasher;
    use foldhash::fast::FixedState;

    #[test]
    fn every_kind_of_text_becomes_the_same_str() {
        let owned = String::from("é");
        for text in [
            Str::from("é"),
            Str::from(&owned),
            Str::from('é'),
            Str::from(Cow::Borrowed("é")),
            Str::from(owned.clone().into_boxed_str()),
        ] {
            assert_eq!(text, "é");
            assert_eq!(text, owned);
        }
        assert_eq!(String::from(Str::from(owned)), "é");
    }

    #[test]
    fn a_map_with_str_keys_is_searched_by_str() {
        let map = BTreeMap::from([(Str::from("b"), 1), (Str::from("a"), 2)]);
        assert_eq!(map.get("a"), Some(&2));
        assert!(map.keys().map(Str::as_str).eq(["a", "b"]));
    }

    /// `Borrow<str>` promises this, and a hash map relies on it to look up a key.
    #[test]
    fn a_str_of_every_length_hashes_like_its_text() {
        let state = FixedState::with_seed(7);
        for length in 0..64 {
            let text = "\u{e9}".repeat(length / 2) + if length % 2 == 0 { "" } else { "a" };
            assert_eq!(state.hash_one(Str::from(&text)), state.hash_one(text.as_str()), "{length} bytes");
        }
    }

    #[test]
    fn debug_quotes_the_text_and_display_does_not() {
        assert_eq!(format!("{0} {0:?}", Str::from("a\"")), "a\" \"a\\\"\"");
        assert_eq!(format!("{:-^5.1}", Str::from("ab")), "--a--");
    }
}
