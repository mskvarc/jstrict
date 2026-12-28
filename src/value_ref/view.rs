//! A value taken apart into an enum to match on.

use crate::{
    document::{NodeGroup, NodeRef},
    kind::Container,
    number::Number,
    value::Value,
    value_ref::{ArrayRef, ObjectRef, Target, ValueRef},
};

/// A JSON value taken apart, so that you can `match` on it.
///
/// ```
/// use jstrict::{ValueRef, View, json};
///
/// /// Describes a value in a few words, for a list or a log.
/// fn summary<'a>(value: impl Into<ValueRef<'a>>) -> String {
///     match value.into().view() {
///         View::Null => "nothing".to_owned(),
///         View::Bool(flag) => if flag { "yes" } else { "no" }.to_owned(),
///         View::Number(number) => format!("the number {number}"),
///         View::String(text) => format!("a text of {} bytes", text.len()),
///         View::Array(items) => format!("{} items", items.len()),
///         View::Object(object) => format!("{} members", object.len()),
///     }
/// }
///
/// assert_eq!(summary(&json!([1, {"a": []}])), "2 items");
/// ```
///
/// If your code calls itself for each level, a deeply nested text can overflow the stack. [`ValueRef::walk`] doesn't
/// recurse, and [`ParseOptions::max_depth`](crate::ParseOptions::max_depth) limits how deep a text can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View<'a> {
    /// The literal `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number, with its text as written.
    Number(&'a Number),
    /// A string, without quotes and escapes.
    String(&'a str),
    /// An array.
    Array(ArrayRef<'a>),
    /// An object.
    Object(ObjectRef<'a>),
}

impl<'a> ValueRef<'a> {
    /// Takes the value apart, so that you can `match` on it.
    ///
    /// ```
    /// use jstrict::{Document, View};
    ///
    /// let doc = Document::parse("[1, true]")?;
    /// if let View::Array(items) = doc.root().view() {
    ///     assert_eq!(items.len(), 2);
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[expect(
        clippy::inline_always,
        reason = "the caller matches on the answer, which is one jump with the match in here and a trip through memory without"
    )]
    #[inline(always)]
    #[must_use]
    pub fn view(self) -> View<'a> {
        match self.target() {
            Target::Value(value) => match value {
                Value::Null => View::Null,
                Value::Bool(bool) => View::Bool(*bool),
                Value::Number(number) => View::Number(number),
                Value::String(string) => View::String(string),
                Value::Array(array) => View::Array(ArrayRef::from(array)),
                Value::Object(object) => View::Object(ObjectRef::from(object)),
            },
            Target::Array(array) => View::Array(ArrayRef::from(array)),
            Target::Object(object) => View::Object(ObjectRef::from(object)),
            Target::Node(node) => View::of_node(node),
        }
    }
}

impl<'a> View<'a> {
    /// Takes the value of a node apart.
    #[expect(clippy::inline_always, reason = "this is a part of `ValueRef::view`")]
    #[inline(always)]
    fn of_node(node: NodeRef<'a>) -> View<'a> {
        let (document, found) = (node.document(), node.node());
        match found.group() {
            NodeGroup::Text => View::String(document.string(found)),
            NodeGroup::Container(Container::Object) => View::Object(ObjectRef::of_node(node)),
            NodeGroup::Container(Container::Array) => View::Array(ArrayRef::of_node(node)),
            NodeGroup::Number => View::Number(Number::from_text(document.text(found))),
            NodeGroup::Bool(bool) => View::Bool(bool),
            NodeGroup::Null => View::Null,
        }
    }
}
