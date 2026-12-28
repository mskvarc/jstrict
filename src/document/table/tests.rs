//! What a node says, and what a table says of one that has too many children to say so.

use crate::{
    document::{
        Document,
        builder::TableBuilder,
        table::{MANY, NONE, Node, NodeGroup, NodeKind, ROOT, Table},
    },
    kind::Container,
};
use alloc::vec::Vec;

/// The table of `{"a":[1,[2],3],"b":null}`.
fn table() -> Table {
    let mut builder = TableBuilder::new(24);
    let object = builder.open_container(Container::Object, NONE, 0, 0).unwrap();
    builder.add(NodeKind::Key, 0, 1, 4).unwrap();
    let array = builder.open_container(Container::Array, object, 1, 5).unwrap();
    builder.add(NodeKind::Number, 0, 6, 7).unwrap();
    let inner = builder.open_container(Container::Array, array, 2, 8).unwrap();
    builder.add(NodeKind::Number, 0, 9, 10).unwrap();
    assert_eq!(builder.close_container(inner, 1, 11), Ok(Some((Container::Array, array, 2))));
    builder.add(NodeKind::Number, 0, 12, 13).unwrap();
    assert_eq!(builder.close_container(array, 3, 14), Ok(Some((Container::Object, object, 1))));
    builder.add(NodeKind::Key, 0, 15, 18).unwrap();
    builder.add(NodeKind::Null, 0, 19, 23).unwrap();
    assert_eq!(builder.close_container(object, 2, 24), Ok(None));
    assert_eq!(builder.close_container(NONE, 0, 24), Ok(None));
    builder.finish().0
}

/// The group comes from single bits, so the numbers of the kinds have to be the right ones.
#[test]
fn a_node_has_the_group_of_its_kind_whatever_its_number_of_children() {
    for (kind, group) in [
        (NodeKind::Null, NodeGroup::Null),
        (NodeKind::False, NodeGroup::Bool(false)),
        (NodeKind::True, NodeGroup::Bool(true)),
        (NodeKind::Number, NodeGroup::Number),
        (NodeKind::String, NodeGroup::Text),
        (NodeKind::EscapedString, NodeGroup::Text),
        (NodeKind::Key, NodeGroup::Text),
        (NodeKind::EscapedKey, NodeGroup::Text),
        (NodeKind::Array, NodeGroup::Container(Container::Array)),
        (NodeKind::Object, NodeGroup::Container(Container::Object)),
    ] {
        let mut node = Node::new(kind, 0, 3, 5);
        assert_eq!((node.group(), node.is_text()), (group, group == NodeGroup::Text), "{kind:?}");
        if node.is_container() {
            node.set_children(u32::MAX);
            assert_eq!(node.group(), group, "{kind:?}");
        }
    }
}

/// The text of a string and of a key comes without quotation marks, and with its escapes decoded.
#[test]
fn a_string_and_a_key_have_a_text() {
    let document = Document::parse(r#"{"a":"b","\u0063":"\n","":""}"#).unwrap();
    let texts = document.table().subtree(ROOT).filter(|(_, node)| node.is_text());
    assert_eq!(texts.map(|(_, node)| document.string(node)).collect::<Vec<_>>(), ["a", "b", "c", "\n", "", ""]);
}

/// On a target with 32 bits this happens for a text of a gigabyte that is one string.
#[test]
fn a_table_that_gets_no_room_for_a_guess_grows_as_it_has_to() {
    let mut builder = TableBuilder::new(usize::MAX);
    for node in 0..100 {
        builder.add(NodeKind::Null, 0, node, node).unwrap();
    }
    assert_eq!(builder.finish().0.after(99), Some(100));
}

#[test]
fn a_node_takes_16_bytes() {
    assert_eq!(size_of::<Node>(), 16);
}

#[test]
fn a_node_has_the_kind_it_was_made_with() {
    for kind in [
        NodeKind::Null,
        NodeKind::False,
        NodeKind::True,
        NodeKind::Number,
        NodeKind::String,
        NodeKind::EscapedString,
        NodeKind::Key,
        NodeKind::EscapedKey,
        NodeKind::Array,
        NodeKind::Object,
    ] {
        let mut node = Node::new(kind, 0, 3, 5);
        assert_eq!(node.kind(), kind);
        node.set_children(MANY - 1);
        assert_eq!((node.kind(), node.children()), (kind, Some(MANY - 1)));
    }
}

#[test]
fn a_container_says_what_is_behind_it_and_in_it() {
    let table = table();
    assert_eq!(table.children(ROOT), Some(2));
    // The nodes are the object, "a", the array, 1, the inner array, 2, 3, "b" and null.
    let after: Vec<_> = (0..9).filter_map(|node| table.after(node)).collect();
    assert_eq!(after, [9, 2, 7, 4, 6, 6, 7, 8, 9]);
    assert_eq!(table.after(9), None);
}

#[test]
fn containers_are_alike_when_they_are_known_to_have_as_many_children() {
    let node = |kind, children| {
        let mut node = Node::new(kind, 0, 3, 5);
        node.set_children(children);
        node
    };
    assert!(node(NodeKind::Array, 2).is_like(node(NodeKind::Array, 2)));
    assert!(!node(NodeKind::Array, 2).is_like(node(NodeKind::Array, 3)));
    assert!(!node(NodeKind::Array, 2).is_like(node(NodeKind::Object, 2)));
    assert!(!node(NodeKind::Array, MANY).is_like(node(NodeKind::Array, u32::MAX)));
}

/// No test can make a text with so many children, so the nodes are changed to say that they have them.
#[test]
fn children_that_a_node_cannot_count_are_counted_one_after_the_other() {
    for many in [MANY, u32::MAX] {
        let mut table = table();
        for node in [0, 2, 4] {
            let node: &mut Node = &mut table.nodes[node];
            node.set_children(many);
            assert_eq!(node.children(), None);
        }
        assert_eq!([0, 2, 4].map(|node| table.children(node)), [2, 3, 1].map(Some));
        assert!(![0, 2, 4].iter().any(|&node| table.nodes[node as usize].is_empty(node)));
    }
    let mut empty = Table::default();
    empty.nodes.push(Node::new(NodeKind::Array, 1, 0, 2));
    empty.nodes[0].set_children(MANY);
    assert_eq!(empty.children(ROOT), Some(0));
    assert!(empty.nodes[0].is_empty(ROOT));
}
