//! Tests of the members with an index, which the public API does not show.

use crate::value::{
    Str,
    Value,
    list::List,
    object::{
        member::Member,
        members::{Members, OBJECT_INDEXED_FROM, Retained},
    },
};
use alloc::format;
use core::ptr;

/// `count` members with the keys `0`, `1` and so on.
fn members(count: usize) -> Members {
    let members = Members::from_list(
        (0..count)
            .map(|key| Member {
                key: Str::from(format!("{key}")),
                value: Value::Null,
            })
            .collect(),
    );
    // Now it's worth an index.
    (0..3).for_each(|_| assert!(members.first("0").is_some()));
    members
}

/// Whether the index has been built.
fn has_index(members: &mut Members) -> bool {
    members.index_mut().is_some()
}

/// Checks that the index is there when it should be, and that the lookups find what the same members without one find by
/// a scan.
fn assert_consistent(members: &Members) {
    let scanned = Members {
        list: List::from_vec(members.as_slice().to_vec()),
        slot: ptr::null_mut(),
    };
    assert_eq!(!members.slot.is_null(), members.list.len() >= OBJECT_INDEXED_FROM);
    for (position, Member { key, .. }) in members.as_slice().iter().enumerate() {
        assert_eq!((members.first(key), members.last(key)), (scanned.first(key), scanned.last(key)), "{key}");
        assert_eq!(members.following(position), scanned.following(position), "after {position}");
    }
    assert_eq!((members.first("absent"), members.last("absent")), (None, None));
}

#[test]
fn an_index_comes_and_goes_with_the_number_of_members() {
    let mut members = members(OBJECT_INDEXED_FROM - 1);
    assert_consistent(&members);
    members.push("new".into(), Value::Null);
    assert_consistent(&members);
    assert!(members.remove("3").is_some());
    assert_consistent(&members);
    members.insert_at(2, "new".into(), Value::Null);
    assert_consistent(&members);
    members.clear();
    assert_consistent(&members);
}

#[test]
fn every_change_leaves_a_right_index() {
    let changes: [fn(&mut Members); 10] = [
        |members| members.push("5".into(), Value::Null),
        |members| members.insert_at(3, "new".into(), Value::Null),
        |members| members.insert_at(3, "5".into(), Value::Null),
        |members| assert!(members.set("5".into(), Value::Null).is_some()),
        |members| assert!(members.remove("7").is_some()),
        |members| assert!(members.remove("5").is_some()),
        |members| assert_eq!(members.rename("5", &"new".into()), 2),
        |members| assert_eq!(members.rename("5", &"6".into()), 2),
        |members| members.retain(|key, _| key != "6"),
        |members| members.sort(),
    ];
    for change in changes {
        let mut members = members(OBJECT_INDEXED_FROM);
        members.push("5".into(), Value::Null);
        change(&mut members);
        assert_consistent(&members);
        assert_consistent(&Members::from_list(members.as_slice().to_vec()));
    }
}

/// The index does not know the key that the first member gets here, and another one built over the list would.
#[test]
fn a_change_keeps_the_index_and_does_not_build_another_one() {
    let changes: [fn(&mut Members); 8] = [
        |members| members.push("5".into(), Value::Null),
        |members| members.insert_at(3, "5".into(), Value::Null),
        |members| assert!(members.set("5".into(), Value::Null).is_some()),
        |members| assert!(members.remove("5").is_some()),
        |members| assert_eq!(members.rename("5", &"new".into()), 2),
        |members| assert_eq!(members.rename("5", &"6".into()), 2),
        |members| assert_eq!(members.rename("5", &"5".into()), 2),
        |members| members.retain(|_, _| true),
    ];
    for change in changes {
        let mut members = members(OBJECT_INDEXED_FROM + 2);
        members.push("5".into(), Value::Null);
        members.vec()[0].key = "unknown".into();
        change(&mut members);
        assert!(has_index(&mut members));
        assert_eq!(members.first("unknown"), None);
    }
}

/// So a copy of an object that was large once takes no more memory than its members explain.
#[test]
fn an_object_that_gets_smaller_gets_a_smaller_index() {
    let count = if cfg!(miri) { 500 } else { 10_000 };
    let mut different = members(count);
    for key in (0..count).rev() {
        assert!(different.remove(&format!("{key}")).is_some());
        assert!(different.index_mut().is_none_or(|(index, _)| !index.is_sparse()), "{key} members are left");
    }
    let mut equal = members(OBJECT_INDEXED_FROM);
    for _ in 0..count {
        equal.push("5".into(), Value::Null);
    }
    assert!(equal.set("5".into(), Value::Null).is_some());
    assert!(equal.index_mut().is_none_or(|(index, _)| !index.is_sparse()));
    assert_consistent(&equal);
}

/// A function of the caller that panics leaves `retain` at any point of its work.
#[test]
fn members_that_were_gone_through_in_part_have_a_right_index() {
    let mut members = members(OBJECT_INDEXED_FROM + 2);
    let part = Retained {
        len: members.list.len(),
        members: &mut members,
    };
    part.members.vec().remove(3);
    drop(part);
    assert_consistent(&members);
}

/// The index of a large object answers, and not a scan. Here it was built over other keys than those in the list.
#[test]
fn a_lookup_in_many_members_does_not_scan_them() {
    let mut members = members(OBJECT_INDEXED_FROM);
    members.push("5".into(), Value::Null);
    for position in [0, 1, 20, 30] {
        members.vec()[position].key = "5".into();
    }
    assert_eq!((members.first("5"), members.last("5")), (Some(5), Some(OBJECT_INDEXED_FROM)));
    assert_eq!(members.following(5), Some(OBJECT_INDEXED_FROM));
    assert_eq!(members.following(0), None);
}
