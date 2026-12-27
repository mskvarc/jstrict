//! Compares parts of two documents node by node.
//!
//! The nodes of a document are in the order of the text, and a container says how many children it has. So two values
//! with the same nodes are the same, and the walk through both lists doesn't have to remember anything on the way. That
//! makes it less work than `lockstep`.
//!
//! It only recognises values that are the same in the same order. When two nodes differ, it doesn't know what's around
//! them, and `lockstep` has to find the answer.

use crate::{
    compare::lockstep::Rule,
    document::{Document, Node, NodeKind},
    number::Number,
    same_text::has_same_bytes,
    value_ref::{Target, ValueRef},
};

/// Whether both values are parts of documents and have the same nodes by `rule`. If not, they can still be the same.
pub(super) fn are_same(left: ValueRef<'_>, right: ValueRef<'_>, rule: Rule) -> bool {
    let (Target::Node(node), Target::Node(other_node)) = (left.target(), right.target()) else {
        return false;
    };
    let (document, other_document) = (node.document(), other_node.document());
    // Equal texts have equal values, and comparing the bytes avoids the walk over the nodes.
    if left.source() == right.source() {
        return true;
    }
    let mut others = other_document.table().subtree(other_node.number());
    let mut nodes = document.table().subtree(node.number());
    let is_same = |(_, node), other| matches!(other, Some((_, other)) if is_same_node((document, node), (other_document, other), rule));
    // Each container has as many children as its counterpart, so both lists end together.
    nodes.all(|node| is_same(node, others.next()))
}

/// Whether two nodes are the same, without looking at what's in them.
#[inline]
fn is_same_node(left: (&Document, Node), right: (&Document, Node), rule: Rule) -> bool {
    left.1.is_like(right.1)
        && match left.1.kind() {
            NodeKind::Null | NodeKind::False | NodeKind::True | NodeKind::Array | NodeKind::Object => true,
            NodeKind::String | NodeKind::Key => has_same_bytes(source(left), source(right)),
            NodeKind::EscapedString | NodeKind::EscapedKey => text(left) == text(right),
            NodeKind::Number => {
                has_same_bytes(source(left), source(right)) || rule.is_same_number(Number::from_text(text(left)), Number::from_text(text(right)))
            }
        }
}

/// Returns the bytes of a node in the source of its document, with quotes and escapes.
#[inline]
fn source((document, node): (&Document, Node)) -> &[u8] {
    let bytes = document.source().as_bytes();
    bytes.get(node.start as usize..node.end as usize).unwrap_or_default()
}

/// Returns the text of a node that has one.
fn text((document, node): (&Document, Node)) -> &str {
    document.text(node)
}
