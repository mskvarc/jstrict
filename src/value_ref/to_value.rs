//! Makes a value from a reference or from the nodes of a document.

use crate::{
    document::{Document, NodeKind, Table, unquoted},
    inline_text::Text,
    kind::Container,
    memory::{self, NoMemory},
    value::{Room, Value, ValueBuilder},
    value_ref::{ArrayRef, ObjectRef, Target, ValueRef},
};
use alloc::vec::Vec;

impl ValueRef<'_> {
    /// Copies the value, so that you own it and can change it.
    ///
    /// `Value::from` does the same. You don't need either for `json!`, `insert` and `push`, which take a reference
    /// directly.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[1.50]")?;
    /// let mut copy = doc.root().to_value();
    /// if let Some(items) = copy.as_array_mut() {
    ///     items.push(2);
    /// }
    /// assert_eq!(copy.to_string(), "[1.50,2]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the memory for a copy from a [`Document`] can't be allocated.
    #[must_use]
    pub fn to_value(self) -> Value {
        match self.target() {
            Target::Value(value) => value.clone(),
            Target::Array(array) => Value::Array(array.clone()),
            Target::Object(object) => Value::Object(object.clone()),
            Target::Node(node) => {
                let value = value_of_nodes(node.document().source(), node.document().table(), node.number());
                assert!(value.is_ok(), "there is no memory for a copy of the value");
                value.unwrap_or_default()
            }
        }
    }
}

/// `From` a reference for a value, which copies what's behind it.
macro_rules! copies {
    ($($source:ty)*) => {$(
        /// Copies what's behind the reference, as [`ValueRef::to_value`] does.
        impl From<$source> for Value {
            fn from(source: $source) -> Value {
                ValueRef::from(source).to_value()
            }
        }
    )*};
}

copies!(&Document ArrayRef<'_> ObjectRef<'_>);

/// Copies what's behind the reference, as [`ValueRef::to_value`] does.
impl From<ValueRef<'_>> for Value {
    fn from(source: ValueRef<'_>) -> Value {
        source.to_value()
    }
}

/// The value at the node `root` with everything in it. The nodes belong to the text `source`. Fails if an allocation
/// does.
pub(crate) fn value_of_nodes(source: &str, table: &Table, root: u32) -> Result<Value, NoMemory> {
    let range = table.node(root).map_or(0..0, |root| root.span().range());
    let first = range.start;
    let text = source.as_bytes().get(range).unwrap_or_default();
    let mut space = Room::new();
    let mut value = ValueBuilder::for_text(text, &mut space);
    // For each open container, the number of the node after it.
    let mut ends = Vec::new();
    for (number, node) in table.subtree(root) {
        let (start, end) = (node.start as usize, node.end as usize);
        let part = |range| Text::part_of(source, range).ok_or(NoMemory);
        let decoded = || table.text(source, node).map(Text::Alone).ok_or(NoMemory);
        match node.kind() {
            NodeKind::Null => value.null(end - first)?,
            NodeKind::False => value.bool(false, end - first)?,
            NodeKind::True => value.bool(true, end - first)?,
            NodeKind::Number => value.number(part(start..end)?, end - first)?,
            NodeKind::String => value.string(part(unquoted(start, end))?, end - first)?,
            NodeKind::EscapedString => value.string(decoded()?, end - first)?,
            NodeKind::Key => value.key(part(unquoted(start, end))?, end - first)?,
            NodeKind::EscapedKey => value.key(decoded()?, end - first)?,
            NodeKind::Array => {
                value.open(Container::Array, start - first)?;
                memory::push(&mut ends, node.after(number))?;
            }
            NodeKind::Object => {
                value.open(Container::Object, start - first)?;
                memory::push(&mut ends, node.after(number))?;
            }
        }
        while ends.pop_if(|end| *end == number + 1).is_some() {
            value.close(end - first)?;
        }
    }
    value.finish().ok_or(NoMemory)
}

#[cfg(test)]
mod tests {
    use crate::{
        kind::Kind,
        value::{Array, Object, Value},
        value_ref::{ArrayRef, ObjectRef, ValueRef},
    };

    #[test]
    fn a_reference_becomes_a_copy() {
        let array: Array = ["a"].into_iter().collect();
        let value = Value::from(&array);
        for copy in [Value::from(&value), ValueRef::from(&value).into(), ArrayRef::from(&array).into()] {
            assert_eq!(copy.as_array().and_then(|items| items.first()?.as_str()), Some("a"));
        }
        assert_eq!(Value::from(ObjectRef::from(&Object::new())).kind(), Kind::Object);
    }
}
