//! The members that are found by a key.

use std::collections::HashMap;

use jstrict::{Member, ObjectRef, ShapeErrorKind, ValueRef};

use crate::representations::content::{Content, assert_same};

/// Asserts that both sides find the same members by their keys, which are those that a look at every member finds.
pub(super) fn assert_same_lookups(node: ValueRef<'_>, value: ValueRef<'_>) {
    let (Some(nodes), Some(values)) = (node.as_object(), value.as_object()) else {
        assert_same(node.get_required("").map(Content::of), value.get_required("").map(Content::of), node.location());
        let (node_found, value_found) = (node.get_optional(""), value.get_optional(""));
        assert_same(node_found.map(|_| ()), value_found.map(|_| ()), node.location());
        return;
    };
    assert_same_pairs(nodes, values);

    let mut by_key: HashMap<&str, Vec<Member<'_>>> = HashMap::new();
    let mut duplicates = Vec::new();
    for member in nodes.members() {
        let same = by_key.entry(member.key()).or_default();
        if !same.is_empty() {
            duplicates.push(member);
        }
        same.push(member);
    }
    assert!(nodes.duplicates().map(Member::span).eq(duplicates.iter().map(|member| member.span())));
    assert!(values.duplicates().map(content).eq(duplicates.iter().copied().map(content)));
    assert_same_hints(nodes.duplicates(), values.duplicates());

    // Among one text more than there are keys, one is no key.
    let absent = (0..=by_key.len()).map(|length| "?".repeat(length)).find(|key| !by_key.contains_key(&**key));
    by_key.insert(absent.as_deref().unwrap_or_default(), Vec::new());
    for (key, same) in by_key {
        let found: Vec<_> = same.iter().map(|member| member.value()).collect();
        assert_eq!((nodes.contains_key(key), values.contains_key(key)), (!same.is_empty(), !same.is_empty()));
        assert!(nodes.get_all(key).map(ValueRef::span).eq(found.iter().map(|value| value.span())));
        assert!(values.get_all(key).map(Content::of).eq(found.iter().copied().map(Content::of)));
        assert_same_hints(nodes.get_all(key), values.get_all(key));
        assert_eq!(nodes.get_last(key).map(ValueRef::span), found.last().map(|value| value.span()));
        assert_eq!(values.get_last(key).map(Content::of), found.last().copied().map(Content::of));
        assert_only_one([node, value], [nodes, values], key, &same);
    }
}

/// Asserts that both sides expect the same number of parts at each step, and that it is one that can come true.
fn assert_same_hints<I: Iterator, J: Iterator>(mut nodes: I, mut values: J) {
    let mut hints = Vec::new();
    loop {
        assert_eq!(nodes.size_hint(), values.size_hint());
        hints.push(nodes.size_hint());
        if nodes.next().is_none() {
            break;
        }
        values.next();
    }
    for (left, (least, most)) in hints.into_iter().rev().enumerate() {
        assert!(least <= left && most.is_some_and(|most| left <= most), "{left} are left");
    }
}

/// The key and the content of a member.
fn content(member: Member<'_>) -> (&str, Content<'_>) {
    (member.key(), Content::of(member.value()))
}

/// Asserts that the pairs of an object are its members.
fn assert_same_pairs(nodes: ObjectRef<'_>, values: ObjectRef<'_>) {
    let pairs = nodes.iter().map(|(key, value)| (key, value.span()));
    assert!(pairs.eq(nodes.members().map(|member| (member.key(), member.value().span()))));
    let pairs = values.iter().map(|(key, value)| (key, Content::of(value)));
    assert!(pairs.eq(values.members().map(content)));
    for members in [nodes, values] {
        assert!(members.keys().zip(members.values().map(Content::of)).eq(members.members().map(content)));
    }
}

/// Asserts that the lookups that allow no duplicate give the only one of `same`, the members with the key `key`, or say
/// which one is too many. They are asked through the object of the document and the one of the value, and through references
/// to both.
fn assert_only_one([node, value]: [ValueRef<'_>; 2], [nodes, values]: [ObjectRef<'_>; 2], key: &str, same: &[Member<'_>]) {
    let (kind, first, place) = match same {
        [] => (Some(ShapeErrorKind::MissingKey), None, node.location()),
        [_] => (None, None, None),
        [first, second, ..] => (Some(ShapeErrorKind::DuplicateKey), first.key_location(), second.key_location()),
    };
    let required = [
        (nodes.get_required(key), values.get_required(key)),
        (node.get_required(key), value.get_required(key)),
    ];
    for (node, value) in required {
        match &node {
            Ok(found) => assert_eq!((None, Some(found.span())), (kind, same.first().map(|only| only.value().span()))),
            Err(error) => assert_eq!((Some(error.kind()), error.first_key_location()), (kind, first)),
        }
        assert_same(node.map(Content::of), value.map(Content::of), place);
    }
    let optional = [
        (nodes.get_optional(key), values.get_optional(key)),
        (node.get_optional(key), value.get_optional(key)),
    ];
    for (node, value) in optional {
        match &node {
            Ok(found) => assert_eq!(found.map(ValueRef::span), same.first().map(|only| only.value().span())),
            Err(error) => assert_eq!((Some(error.kind()), error.first_key_location()), (kind, first)),
        }
        assert_same(node.map(|found| found.map(Content::of)), value.map(|found| found.map(Content::of)), place);
    }
}
