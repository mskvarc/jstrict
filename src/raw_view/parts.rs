//! The iterators over the items of an array and the members of an object in a text that's known to be JSON.

use crate::{
    parse,
    raw_value::RawValue,
    scan::{end_of_container, end_of_string},
};
use alloc::borrow::Cow;
use core::{fmt, iter::FusedIterator};

/// The remaining part of an array or an object.
#[derive(Clone, Copy)]
struct Parts<'a> {
    /// The text from the first byte that hasn't been read, up to and with the closing bracket.
    rest: &'a str,
}

impl<'a> Parts<'a> {
    /// All parts of `container`, whose first byte is the opening bracket.
    fn of(container: &'a str) -> Parts<'a> {
        Parts {
            rest: container.get(1..).unwrap_or_default(),
        }
    }

    /// Returns the text of the next value or key, or `None` at the closing bracket.
    ///
    /// The text is JSON, so whatever stands between two of them is whitespace and one comma or colon, and what isn't a
    /// string or a container ends in front of a comma, a bracket or whitespace (RFC 8259 section 2).
    fn next(&mut self) -> Option<&'a str> {
        let bytes = self.rest.as_bytes();
        let start = bytes.iter().position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b',' | b':'))?;
        let from_here = bytes.get(start..)?;
        let length = match from_here.first()? {
            b'"' => end_of_string(from_here),
            b'[' | b'{' => end_of_container(from_here),
            b']' | b'}' => {
                self.rest = "";
                return None;
            }
            _ => from_here
                .iter()
                .position(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}'))?,
        };
        let end = start + length;
        let part = self.rest.get(start..end)?;
        self.rest = self.rest.get(end..)?;
        Some(part)
    }

    /// Returns the next value.
    fn value(&mut self) -> Option<&'a RawValue> {
        self.next().map(RawValue::from_text)
    }

    /// Returns the next key and its value.
    fn member(&mut self) -> Option<(Cow<'a, str>, &'a RawValue)> {
        let key = self.next()?;
        Some((text_of_string(key), self.value()?))
    }
}

/// Returns the text of a string that's known to be JSON, without its quotation marks and escapes.
pub(super) fn text_of_string(string: &str) -> Cow<'_, str> {
    let inside = string.get(1..string.len().saturating_sub(1)).unwrap_or_default();
    if inside.as_bytes().contains(&b'\\') {
        Cow::Owned(parse::decoded(string))
    } else {
        Cow::Borrowed(inside)
    }
}

/// The items of an array in a [`RawValue`], in order.
///
/// You get it from [`RawValue::view`]. Each step passes over one item and checks nothing.
///
/// ```
/// use jstrict::{RawValue, RawView};
///
/// let rows = RawValue::parse("[ [1, 2], {\"a\": [3]}, 4 ]")?;
/// if let RawView::Array(rows) = rows.view() {
///     let texts: Vec<&str> = rows.map(RawValue::as_str).collect();
///     assert_eq!(texts, ["[1, 2]", "{\"a\": [3]}", "4"]);
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct RawValueItems<'a> {
    /// The remaining items.
    parts: Parts<'a>,
}

impl<'a> RawValueItems<'a> {
    /// The items of the array with this text.
    pub(super) fn of(array: &'a str) -> RawValueItems<'a> {
        RawValueItems { parts: Parts::of(array) }
    }
}

impl fmt::Debug for RawValueItems<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<'a> Iterator for RawValueItems<'a> {
    type Item = &'a RawValue;

    fn next(&mut self) -> Option<&'a RawValue> {
        self.parts.value()
    }
}

impl FusedIterator for RawValueItems<'_> {}

/// The members of an object in a [`RawValue`], as key and value pairs, in order.
///
/// You get it from [`RawValue::view`]. Each step passes over one value and checks nothing. A key borrows from the text
/// unless it has an escape, and a duplicate key comes up every time it occurs.
///
/// ```
/// use jstrict::{RawValue, RawView};
///
/// let point = RawValue::parse(r#"{"x": 1.50, "y": [2]}"#)?;
/// if let RawView::Object(members) = point.view() {
///     let texts: Vec<String> = members
///         .map(|(key, value)| format!("{key}={value}"))
///         .collect();
///     assert_eq!(texts, ["x=1.50", "y=[2]"]);
/// }
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct RawValueMembers<'a> {
    /// The remaining members.
    parts: Parts<'a>,
}

impl<'a> RawValueMembers<'a> {
    /// The members of the object with this text.
    pub(super) fn of(object: &'a str) -> RawValueMembers<'a> {
        RawValueMembers { parts: Parts::of(object) }
    }
}

impl fmt::Debug for RawValueMembers<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.clone()).finish()
    }
}

impl<'a> Iterator for RawValueMembers<'a> {
    type Item = (Cow<'a, str>, &'a RawValue);

    fn next(&mut self) -> Option<(Cow<'a, str>, &'a RawValue)> {
        self.parts.member()
    }
}

impl FusedIterator for RawValueMembers<'_> {}
