//! Finds the path to a location that the caller has from an error or a value.
//!
//! Errors don't store a path. Finding one means reading the text again up to the location, and most errors are never
//! shown. The parser reads the text once more here and stops at the location. What it expects there says which part of
//! the innermost container comes next.

use crate::{
    location::Location,
    parse::{
        expected::Expected,
        fault::{Fault, FaultKind},
        limits::Limits,
        padded::Padded,
        read,
    },
    pointer,
    value::{Str, Value},
};
use alloc::string::String;

impl Location {
    /// Returns the path to this location as a JSON Pointer (RFC 6901). `text` has to be the text that the location
    /// comes from.
    ///
    /// For a value it's the path of that value, and for a key that of its member. So an error from a lookup or a type
    /// gives you the name of the field that's wrong. The error for a missing key has the path of the object. The path
    /// of the whole text is empty.
    ///
    /// If the text stops being JSON at this location, you get the path of the innermost value or member that it's in. A
    /// member starts once its key is complete, and an item starts after the comma before it. So `{"a": }` has the path
    /// `/a`, and `[1, ]` has `/1`. The first item starts with any character other than `]`. Whatever directly follows a
    /// number or a literal belongs to it, up to a quote, a comma, a colon or a bracket, so `{"day": 2026-12-26}` has
    /// the path `/day`. Between two items or members, as in `[1 2]`, you get the path of the container.
    ///
    /// ```
    /// use jstrict::{Document, Error};
    ///
    /// fn count(text: &str) -> Result<u32, Error> {
    ///     let doc = Document::parse(text)?;
    ///     let order = doc.root().get_required("order")?;
    ///     Ok(order.read_required("count")?)
    /// }
    ///
    /// /// A server's error response. The server still has the text at that point.
    /// fn problem(text: &str, error: &Error) -> String {
    ///     let path = error.location().map(|at| at.path_in(text));
    ///     format!("{}: {error:#}", path.unwrap_or_default())
    /// }
    ///
    /// for (text, expected) in [
    ///     (
    ///         r#"{"order": {"count": -1}}"#,
    ///         "/order/count: expected a number that fits u32, found -1",
    ///     ),
    ///     (r#"{"order": {}}"#, r#"/order: missing key "count""#),
    ///     (
    ///         r#"{"order": {"count": }}"#,
    ///         "/order/count: expected a value after ':', found '}'",
    ///     ),
    /// ] {
    ///     let answer = count(text).map_err(|error| problem(text, &error));
    ///     assert_eq!(answer, Err(expected.to_owned()));
    /// }
    /// ```
    ///
    /// This reads the text again up to the location. That's fine for an error that somebody will look at, but don't do
    /// it for every value in a loop. For that, use the [`path`](crate::iter::ValueRefWalk::path) of a walk.
    ///
    /// Members with a duplicate key have the same path. If the location comes from another text, the path means
    /// nothing. It's empty if there isn't enough memory for a copy of the text up to the location.
    #[must_use]
    pub fn path_in(self, text: impl AsRef<[u8]>) -> String {
        let (text, span) = (text.as_ref(), self.span());
        let front = text.get(..span.start()).unwrap_or(text);
        path_behind(read::valid_start(front), text.get(span.range()).unwrap_or_default())
    }
}

/// The path of what starts with the bytes `at_location`, after the text `front`.
fn path_behind(front: &str, at_location: &[u8]) -> String {
    let Ok(text) = Padded::copy(front) else {
        return String::new();
    };
    let (table, end) = read::nodes_up_to_fault(&text, Limits::NONE);
    let expected = match end {
        Err(Fault {
            kind: FaultKind::End(expected),
            ..
        }) => Some(expected),
        // The nodes so far don't reach up to the location.
        Err(Fault { kind: FaultKind::NoMemory, .. }) => return String::new(),
        // The text before a location can be complete, and if it's another text, anything can be wrong with it.
        Ok(()) | Err(_) => None,
    };
    if table.ends_with_a_word(front) && at_location.first().is_some_and(|&byte| belongs_to_a_word(byte)) {
        return table.path_to_last(front);
    }
    let (mut path, items) = table.path_to_end(front);
    // The path of a member or of the whole text is also that of its value, so only an item can be missing from it.
    let index = items.filter(|_| expected.is_some_and(|expected| is_in_an_item(expected, at_location)));
    if let Some(index) = index {
        pointer::push_index(&mut path, index);
    }
    if let Some(Expected::FirstKey | Expected::Key) = expected
        && let Some(key) = key(at_location)
    {
        pointer::push_key(&mut path, &key);
    }
    path
}

/// Whether an array has already started an item where the text breaks off. The grammar wants `expected` there, and the
/// text continues with `at_location`.
///
/// A string that breaks off can also be a key. In that case the container around it is an object, which has no items.
fn is_in_an_item(expected: Expected, at_location: &[u8]) -> bool {
    match expected {
        // The array can end here, so there's only an item if something follows. No location is that of the closing
        // bracket.
        Expected::FirstItem => !at_location.is_empty(),
        Expected::Item | Expected::Null | Expected::True | Expected::False | Expected::Digit | Expected::StringCharacter | Expected::Escape => true,
        Expected::Value
        | Expected::MemberValue
        | Expected::NextItem
        | Expected::FirstKey
        | Expected::Key
        | Expected::Colon
        | Expected::NextMember
        | Expected::End
        | Expected::LoneZero => false,
    }
}

/// Whether `byte` belongs to the number or literal right before it.
///
/// JSON has no such text, but it's what you get when somebody forgets the quotes around a date or writes a leading
/// zero.
fn belongs_to_a_word(byte: u8) -> bool {
    !matches!(byte, b'"' | b',' | b':' | b'[' | b']' | b'{' | b'}' | b' ' | b'\t' | b'\n' | b'\r')
}

/// The key in `bytes`, including its quotes, if they are one. A key is written like any other string.
fn key(bytes: &[u8]) -> Option<Str> {
    match read::read_value(bytes, Limits::NONE) {
        Ok(Value::String(key)) => Some(key),
        Ok(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) | Err(_) => None,
    }
}
