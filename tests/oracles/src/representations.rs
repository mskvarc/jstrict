//! Every way to read a value, tried on a document and on the value that is copied out of it.
//!
//! The walk in [`parsers::jstrict`](crate::parsers::jstrict) shows that both hold what the text says. This shows that each
//! method of `ValueRef`, `ArrayRef`, `ObjectRef` and `Member` says the same about both of them, and that `walk` gives every
//! value in order. `content` compares a value alone, `lookups` the members that are found by a key, and `places` the places
//! and their paths with the text.

mod content;
mod lookups;
mod places;

#[cfg(test)]
mod tests;

use jstrict::{Document, Member, ValueRef, View};

use crate::representations::{
    content::{Content, assert_same_conversions},
    lookups::assert_same_lookups,
    places::Cursor,
};

/// Something that is still to be read on both sides, that of the document first.
enum Part<'a> {
    /// A value.
    Value(ValueRef<'a>, ValueRef<'a>),
    /// A key with its value.
    Member(Member<'a>, Member<'a>),
}

/// Reads the document of `text` and its copy through every method, if jstrict accepts the text.
///
/// The text of each value is also parsed on its own. In a text of more than 32 levels this leaves arrays and objects out. The
/// path of each value is followed from the root. In a long text this is done for some of them.
///
/// # Panics
///
/// Panics where the two say something else, where a lookup does not find what a look at every member finds, and where a
/// place is not the one of its value.
pub fn assert_alike(text: &[u8]) {
    let Ok(document) = Document::parse(text) else { return };
    let copy = document.root().to_value();
    let mut cursor = Cursor::new(document.source());
    let (mut nodes_in_order, mut values_in_order) = (document.root().walk(), ValueRef::from(&copy).walk());
    let mut open = vec![Part::Value(document.root(), ValueRef::from(&copy))];
    while let Some(part) = open.pop() {
        let first = open.len();
        match part {
            Part::Member(node, member) => {
                assert_eq!(node.key(), member.key());
                assert_eq!((member.span(), member.key_span(), member.key_location()), (None, None, None));
                cursor.assert_key(node);
                open.push(Part::Value(node.value(), member.value()));
            }
            Part::Value(node, value) => {
                assert_eq!(Content::of(node), Content::of(value));
                assert_eq!(nodes_in_order.next().map(ValueRef::span), Some(node.span()));
                assert_eq!(values_in_order.next().map(Content::of), Some(Content::of(value)));
                assert_eq!((nodes_in_order.key(), nodes_in_order.depth()), (values_in_order.key(), values_in_order.depth()));
                assert_eq!((value.span(), value.location(), value.source()), (None, None, None));
                cursor.assert_value(node);
                cursor.assert_path(document.root(), node, || nodes_in_order.path());
                assert_same_conversions(node, value);
                assert_same_lookups(node, value);
                if let (View::Array(nodes), View::Array(values)) = (node.view(), value.view()) {
                    open.extend(all(nodes.iter()).zip(all(values.iter())).map(|(node, value)| Part::Value(node, value)));
                }
                if let (View::Object(nodes), View::Object(values)) = (node.view(), value.view()) {
                    let members = all(nodes.members()).zip(all(values.members()));
                    open.extend(members.map(|(node, member)| Part::Member(node, member)));
                }
            }
        }
        // The last one is taken first, so this keeps the order of the text.
        if let Some(parts) = open.get_mut(first..) {
            parts.reverse();
        }
    }
    assert!(
        nodes_in_order.next().is_none() && values_in_order.next().is_none(),
        "a walk gives more than there is"
    );
}

/// What an iterator gives that knows how much is left.
fn all<I: ExactSizeIterator>(mut parts: I) -> impl Iterator<Item = I::Item> {
    let mut found = Vec::with_capacity(parts.len());
    for left in (0..parts.len()).rev() {
        found.extend(parts.next());
        assert_eq!((parts.len(), parts.size_hint()), (left, (left, Some(left))));
    }
    assert!(parts.next().is_none() && parts.next().is_none(), "an iterator has more than it says");
    found.into_iter()
}
