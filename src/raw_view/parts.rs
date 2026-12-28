//! The iterators over the items of an array and the members of an object in a text that's known to be JSON.

use crate::{
    parse::text_of_string,
    raw_value::RawValue,
    scan::children::{Child, Children},
};
use alloc::borrow::Cow;
use core::{fmt, iter::FusedIterator};

/// Returns the text of a key without its quotation marks and escapes.
#[inline]
fn text_of_key(key: Child<'_>) -> Cow<'_, str> {
    if key.has_escape {
        text_of_string(key.text)
    } else {
        Cow::Borrowed(key.text.get(1..key.text.len().saturating_sub(1)).unwrap_or_default())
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
    parts: Children<'a>,
}

impl<'a> RawValueItems<'a> {
    /// The items of the array with this text.
    pub(super) fn of(array: &'a str) -> RawValueItems<'a> {
        RawValueItems { parts: Children::of(array) }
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
        self.parts.item().map(|item| RawValue::from_text(item.text))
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
    parts: Children<'a>,
}

impl<'a> RawValueMembers<'a> {
    /// The members of the object with this text.
    pub(super) fn of(object: &'a str) -> RawValueMembers<'a> {
        RawValueMembers { parts: Children::of(object) }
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
        let (key, value) = self.parts.member()?;
        Some((text_of_key(key), RawValue::from_text(value.text)))
    }
}

impl FusedIterator for RawValueMembers<'_> {}
