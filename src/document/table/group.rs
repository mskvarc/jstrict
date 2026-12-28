//! The kinds of nodes in groups, for whoever takes a value apart.

use crate::{
    document::table::{KIND_MASK, Node, NodeKind},
    kind::Container,
};

/// A [`NodeKind`] as one of three groups, which two of its bits tell apart, and what the other two say about it.
///
/// Most nodes of most texts are strings and keys. A `match` on this finds them with one jump, where one on all kinds
/// takes several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeGroup {
    /// The literal `null`.
    Null,
    /// The literal `true` or `false`.
    Bool(bool),
    /// A number.
    Number,
    /// A string or a key, with or without an escape.
    Text,
    /// An array or an object.
    Container(Container),
}

impl Node {
    /// Returns the group of its kind.
    #[inline]
    pub(crate) fn group(self) -> NodeGroup {
        if self.is_text() {
            NodeGroup::Text
        } else if self.is_container() {
            NodeGroup::Container(if self.is_odd() { Container::Object } else { Container::Array })
        } else {
            // With the number named here, the compiler knows the kind when it comes to its text.
            match self.head & KIND_MASK {
                1 => NodeGroup::Bool(false),
                2 => NodeGroup::Bool(true),
                3 => NodeGroup::Number,
                _ => NodeGroup::Null,
            }
        }
    }

    /// Whether it's a string or a key, with or without an escape.
    #[inline]
    pub(crate) fn is_text(self) -> bool {
        self.head & 0b1100 == NodeKind::String as u32
    }

    /// Returns the lowest bit of the kind. It tells an object from an array, and a text with an escape from one without.
    #[inline]
    pub(super) fn is_odd(self) -> bool {
        self.head & 1 != 0
    }
}
