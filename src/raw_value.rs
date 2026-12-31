//! The text of a value that's known to be JSON.

#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc;
use alloc::{borrow::ToOwned, boxed::Box};
use core::{fmt, ptr};

/// The text of one JSON value, checked once and kept exactly as written.
///
/// Use it for JSON that you pass on without looking into it, such as a member that belongs to somebody else, a database
/// column, or a part of a response that you wrote earlier. `to_string` and the other functions that write your types
/// copy the text as it is, including its whitespace, its escapes and the spelling of its numbers. A
/// [`Value`](crate::Value) would lose the first two, and it would have to be built and written again.
///
/// Like `str`, it has no size of its own, so you hold it as a `&RawValue`, a `Box<RawValue>` or an `Arc<RawValue>`.
///
/// - [`RawValue::parse`] checks a text and borrows it, and [`RawValue::parse_bytes`] does the same for bytes.
///   `Box::<RawValue>::try_from(string)` checks a `String` and keeps it.
/// - [`ValueRef::raw`](crate::ValueRef::raw) returns a part of a [`Document`](crate::Document) without another check,
///   because the parser already did it. `Box::<RawValue>::from(value)` copies a part of a document as written, and
///   writes a [`Value`](crate::Value) as compact JSON.
/// - `raw.to_owned()` returns a `Box<RawValue>`. `Arc::from(raw)` makes an `Arc<RawValue>` from a reference or a box.
/// - [`RawValue::from_str_unchecked`] and [`RawValue::from_string_unchecked`] skip the check, for a text that was
///   checked before. They're `unsafe`, because everything that takes a raw value relies on its text.
///
/// However you get one, it starts and ends with the value, with no whitespace around it. Safe code can't make one from
/// a text that isn't JSON.
///
/// To look inside, use [`view`](RawValue::view), which finds the items or members one by one, or
/// [`Document::parse(raw)`](crate::Document::parse) if you need more than a few of them. There's no `==`, because it
/// could mean the same text or the same value. Compare [`as_str`](RawValue::as_str) for the text, and use
/// [`is_equivalent`](RawValue::is_equivalent) for the meaning.
///
/// The check refuses what isn't JSON and nothing else, so duplicate keys and any depth of nesting get through. To
/// refuse those, parse a document with [`ParseOptions`](crate::ParseOptions) and take the [`raw`](crate::ValueRef::raw)
/// of its root.
///
/// ```
/// use jstrict::{Document, RawValue};
///
/// let doc = Document::parse(r#"{"id": 7, "payload": {"total" : 10.50}}"#)?;
/// let payload: Option<&RawValue> = doc.root().get_required("payload")?.raw();
/// assert_eq!(payload.map(RawValue::as_str), Some(r#"{"total" : 10.50}"#));
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # In your own types
///
/// With the `serde` feature, a field can be a `Box<RawValue>`, or a `&RawValue` that borrows from a document.
#[cfg_attr(feature = "serde", doc = "```")]
#[cfg_attr(not(feature = "serde"), doc = "```ignore")]
/// use jstrict::RawValue;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct Event {
///     id: u32,
///     payload: Box<RawValue>,
/// }
///
/// let text = r#"{"id":7,"payload":{"total" : 10.50}}"#;
/// let event: Event = jstrict::from_str(text)?;
/// assert_eq!(jstrict::to_string(&event)?, text);
/// # Ok::<(), jstrict::Error>(())
/// ```
/// 
/// For an `Arc<RawValue>` in a type, turn on the `rc` feature of serde with
/// `serde = { version = "1.0.230", features = ["derive", "rc"] }`, because neither the trait nor `Arc` belongs to jstrict.
/// `to_string(&*raw)` works without it.
///
/// Only the serializers and deserializers of jstrict pass the text through. Another format writes the value that the text
/// represents, and a `Box<RawValue>` read from another format has the text that a [`Value`](crate::Value) from there would
/// have. So **a decimal such as `1.5` from YAML or TOML is an error,** because a text format may have rounded it. You can
/// only get a `&RawValue` from a document. A wrapper around the serializer of jstrict can change a string on its way, so
/// what goes through one is read again and written as compact JSON.
#[repr(transparent)]
pub struct RawValue {
    /// A value as RFC 8259 section 3 defines it, without whitespace around it.
    text: str,
}

impl RawValue {
    /// The value with the text `text`, which the parser has to have accepted, without whitespace around it.
    pub(crate) fn from_text(text: &str) -> &RawValue {
        let raw: *const RawValue = ptr::from_ref(text) as *const RawValue;
        #[expect(unsafe_code, reason = "a `&str` becomes a `&RawValue` of the same text")]
        // SAFETY: `RawValue` is `repr(transparent)` over `str`, so `raw` has the layout, the length and the lifetime of
        // `text`. It's up to the caller that the text is JSON, and no unsafe code relies on it.
        let raw = unsafe { &*raw };
        raw
    }

    /// Like [`RawValue::from_text`], for a text that moves.
    pub(crate) fn from_box(text: Box<str>) -> Box<RawValue> {
        let raw: *mut RawValue = Box::into_raw(text) as *mut RawValue;
        #[expect(unsafe_code, reason = "a `Box<str>` becomes a `Box<RawValue>` of the same text")]
        // SAFETY: `raw` comes from a box and goes back into one. `RawValue` is `repr(transparent)` over `str`, so the memory
        // has the size and the alignment that the new box gives back.
        let raw = unsafe { Box::from_raw(raw) };
        raw
    }

    /// Returns the text of the value, as written.
    ///
    /// To look inside, use [`view`](RawValue::view), or pass it to [`Value::parse`](crate::Value::parse) or
    /// [`Document::parse`](crate::Document::parse).
    ///
    /// ```
    /// use jstrict::{RawValue, Value};
    ///
    /// let raw = RawValue::parse(" [1.50, 2] ")?;
    /// assert_eq!(raw.as_str(), "[1.50, 2]");
    /// let value = Value::parse(raw)?;
    /// assert_eq!(value.to_string(), "[1.50,2]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[doc(alias = "get")]
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// Writes the text. Formatter flags have no effect.
impl fmt::Display for RawValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for RawValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl AsRef<str> for RawValue {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for RawValue {
    fn as_ref(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl ToOwned for RawValue {
    type Owned = Box<RawValue>;

    fn to_owned(&self) -> Box<RawValue> {
        RawValue::from_box(self.as_str().into())
    }
}

impl Clone for Box<RawValue> {
    fn clone(&self) -> Box<RawValue> {
        (**self).to_owned()
    }
}

/// Copies the text.
impl From<&RawValue> for Box<RawValue> {
    fn from(raw: &RawValue) -> Box<RawValue> {
        raw.to_owned()
    }
}

/// Copies the text. You can also make an `Arc<RawValue>` from a `Box<RawValue>`.
#[cfg(target_has_atomic = "ptr")]
impl From<&RawValue> for Arc<RawValue> {
    fn from(raw: &RawValue) -> Arc<RawValue> {
        let text: Arc<str> = raw.as_str().into();
        let raw: *const RawValue = Arc::into_raw(text) as *const RawValue;
        #[expect(unsafe_code, reason = "an `Arc<str>` becomes an `Arc<RawValue>` of the same text, without another copy")]
        // SAFETY: `raw` comes from `Arc::into_raw` and goes back into an `Arc` once. `RawValue` is `repr(transparent)` over
        // `str`, so it has the size and the alignment of what the `Arc` was made with.
        let raw = unsafe { Arc::from_raw(raw) };
        raw
    }
}

#[cfg(test)]
mod tests {
    use crate::raw_value::RawValue;
    use alloc::{borrow::ToOwned, boxed::Box, format, string::ToString, sync::Arc, vec};

    /// Each text goes through every form, including ones whose length doesn't fit into a word.
    #[test]
    fn a_text_stays_the_same_in_each_form() {
        for text in ["0", "\"\u{e9}\"", "[ 1.50, {\"a\" : null} ]"] {
            let raw = RawValue::from_text(text);
            assert_eq!((raw.as_str(), raw.as_str().as_ptr()), (text, text.as_ptr()));
            let owned: Box<RawValue> = raw.to_owned();
            let copies = vec![owned.clone(), raw.into(), owned];
            for copy in copies {
                assert_eq!(copy.as_str(), text);
                let shared: Arc<RawValue> = Arc::from(copy);
                let other = Arc::clone(&shared);
                drop(shared);
                assert_eq!(other.as_str(), text);
                let back: Box<RawValue> = (*other).to_owned();
                let (bytes, same): (&[u8], &str) = ((*back).as_ref(), (*back).as_ref());
                assert_eq!((bytes, same), (text.as_bytes(), text));
            }
            let shared: Arc<RawValue> = Arc::from(raw);
            assert_eq!([shared.to_string(), format!("{shared:?}"), format!("{shared:#}")], [text, text, text]);
        }
    }

    #[test]
    fn a_box_keeps_the_memory_of_its_text() {
        let text: Box<str> = "[1, 2]".into();
        let place = text.as_ptr();
        let raw = RawValue::from_box(text);
        assert_eq!((raw.as_str(), raw.as_str().as_ptr()), ("[1, 2]", place));
    }
}
