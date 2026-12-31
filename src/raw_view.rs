//! A look into a [`RawValue`] without a parse.
//!
//! The text of a [`RawValue`] is JSON already, so nothing here checks it or can fail. `parts` goes through the items of
//! an array or the members of an object and steps over each value as a whole. A string with an escape goes back to the
//! parser, which has the only code that decodes one.

mod parts;
#[cfg(test)]
mod tests;

pub use crate::raw_view::parts::{RawValueItems, RawValueMembers};

use crate::{kind::Kind, number::Number, parse::text_of_string, raw_value::RawValue};
use alloc::borrow::Cow;

/// A [`RawValue`] taken apart by one level, so that you can `match` on it.
///
/// It's to a [`RawValue`] what [`View`](crate::View) is to a [`ValueRef`](crate::ValueRef). The parts of an array or an
/// object are raw values again. A `match` that names all six variants needs no `_`, because JSON has no other kind of
/// value.
///
/// ```
/// use jstrict::{RawValue, RawView};
///
/// /// The text of the last member `type`, wherever the text of the object comes from.
/// fn type_of(entity: &RawValue) -> Option<&RawValue> {
///     match entity.view() {
///         RawView::Object(members) => members
///             .filter(|(key, _)| key == "type")
///             .map(|(_, value)| value)
///             .last(),
///         _ => None,
///     }
/// }
///
/// let entity = RawValue::parse(r#"{"id": "urn:a", "type": ["A", "B"]}"#)?;
/// assert_eq!(type_of(entity).map(RawValue::as_str), Some(r#"["A", "B"]"#));
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub enum RawView<'a> {
    /// The literal `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, with its text as written.
    Number(&'a Number),
    /// A string, without quotes and escapes. It borrows from the text if the string has no escape.
    String(Cow<'a, str>),
    /// The items of an array, in order.
    Array(RawValueItems<'a>),
    /// The members of an object, in order.
    Object(RawValueMembers<'a>),
}

impl RawValue {
    /// Returns the kind of the value. This only looks at the first byte of the text.
    ///
    /// ```
    /// use jstrict::{Kind, RawValue};
    ///
    /// assert_eq!(RawValue::parse(" {\"a\": 1}")?.kind(), Kind::Object);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self.as_str().as_bytes().first() {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::Array,
            Some(b'"') => Kind::String,
            Some(b't' | b'f') => Kind::Bool,
            Some(b'n') | None => Kind::Null,
            Some(_) => Kind::Number,
        }
    }

    /// Takes the value apart by one level, without parsing the rest.
    ///
    /// The items of an array and the members of an object are found one by one while you iterate. Each step passes over
    /// one value, whatever is in it, and allocates nothing but the text of a key with an escape. So a value that lies
    /// deep is passed over once for each level above it. If you need more than a few members or go down many levels,
    /// [`Document::parse`](crate::Document::parse) is faster.
    ///
    /// Everything borrows from the text and not from this call, so a function can return a part of what it got. To
    /// read several members, go through them once:
    ///
    /// ```
    /// use jstrict::{RawValue, RawView};
    ///
    /// let entity = RawValue::parse(r#"{"id": "urn:a", "speed": {"value": 1.50}, "type": "Car"}"#)?;
    /// let (mut id, mut speed) = (None, None);
    /// if let RawView::Object(members) = entity.view() {
    ///     for (key, value) in members {
    ///         match &*key {
    ///             "id" => id = Some(value),
    ///             "speed" => speed = Some(value),
    ///             _ => {}
    ///         }
    ///     }
    /// }
    /// assert_eq!(id.map(RawValue::as_str), Some("\"urn:a\""));
    /// assert_eq!(speed.map(RawValue::as_str), Some(r#"{"value": 1.50}"#));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn view(&self) -> RawView<'_> {
        let text = self.as_str();
        match self.kind() {
            Kind::Null => RawView::Null,
            Kind::Bool => RawView::Bool(text == "true"),
            Kind::Number => RawView::Number(Number::from_text(text)),
            Kind::String => RawView::String(text_of_string(text)),
            Kind::Array => RawView::Array(RawValueItems::of(text)),
            Kind::Object => RawView::Object(RawValueMembers::of(text)),
        }
    }
}
