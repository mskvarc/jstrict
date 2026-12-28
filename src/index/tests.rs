//! Tests of the index on its own, with the keys in a slice.

use crate::{
    index::{Index, Slot, remove_positions, spread},
    same_text::is_same,
};
use alloc::{format, string::String, vec, vec::Vec};
use core::cell::Cell;

/// Gives the key of a member by its position.
fn key_in<'k>(keys: &'k [&'k str]) -> impl Fn(usize) -> Option<&'k str> {
    |position| keys.get(position).copied()
}

/// The index over `keys`.
fn index(keys: &[&str]) -> Index {
    Index::new(keys.iter().copied(), key_in(keys)).unwrap()
}

/// Every list of up to `len` keys, each of which is `a`, `b` or `c`.
pub(super) fn lists(len: usize) -> Vec<Vec<&'static str>> {
    let mut lists = vec![vec![]];
    let mut from = 0;
    for _ in 0..len {
        let longer: Vec<_> = lists[from..]
            .iter()
            .flat_map(|list| ["a", "b", "c"].map(|key| [list.as_slice(), &[key]].concat()))
            .collect();
        from = lists.len();
        lists.extend(longer);
    }
    lists
}

/// How long the lists are of which every one is tried.
pub(super) const LEN: usize = if cfg!(miri) { 3 } else { 6 };

/// Checks every answer of `index` against a scan of `keys`.
fn assert_answers(index: &Index, keys: &[&str]) {
    for (position, &key) in keys.iter().enumerate() {
        let first = keys.iter().position(|&known| known == key);
        let last = keys.iter().rposition(|&known| known == key);
        assert_eq!(index.find(key, key_in(keys)), first.zip(last), "{key} in {keys:?}");
        let following = keys.iter().skip(position + 1).position(|&known| known == key);
        assert_eq!(
            index.following(position),
            following.map(|steps| position + 1 + steps),
            "after {position} in {keys:?}"
        );
    }
    assert_eq!(index.find("absent", key_in(keys)), None);
    assert_eq!(index.following(keys.len()), None);
    index.rings.assert_complete(index.table.iter().map(|slot| slot.ring));
}

#[test]
fn a_key_leads_to_its_first_and_last_member_and_each_member_to_the_next() {
    for keys in lists(LEN) {
        assert_answers(&index(&keys), &keys);
    }
    let keys = ["a", "", "\0", "a", "\0\0", "a"];
    assert_answers(&index(&keys), &keys);
    assert_eq!(index(&keys).find("a", key_in(&keys)), Some((0, 5)));
}

#[test]
fn a_member_goes_in_at_every_position() {
    for keys in lists(LEN - 1) {
        for at in 0..keys.len() {
            for key in ["a", "new"] {
                let mut index = index(&keys);
                index.insert(at.try_into().unwrap(), key, key_in(&keys));
                let mut longer = keys.clone();
                longer.insert(at, key);
                assert_answers(&index, &longer);
            }
        }
    }
}

/// Checks the index over `keys` after the members with the key `a` have gone, all of them and all but the first ones.
fn assert_removal(keys: &[&str]) {
    let positions: Vec<usize> = (0..keys.len()).filter(|&position| keys[position] == "a").collect();
    for kept in 0..positions.len() {
        let gone = &positions[kept..];
        let mut index = index(keys);
        index.remove("a", gone);
        let mut left = keys.to_vec();
        remove_positions(&mut left, gone);
        assert!(
            left.iter()
                .eq(keys.iter().enumerate().filter(|(position, _)| !gone.contains(position)).map(|(_, key)| key))
        );
        assert_answers(&index, &left);
    }
}

#[test]
fn the_last_members_with_a_key_go_out() {
    for keys in lists(LEN) {
        assert_removal(&keys);
    }
    // Many members that go out, side by side, with few others between them, and with many.
    assert_removal(&["a"; 20]);
    assert_removal(&["a", "b", "a", "c"].repeat(8));
    assert_removal(&["b", "b", "c", "b", "a", "d", "b", "d", "c", "b", "d", "a", "b", "d", "b", "d"].repeat(8));
}

#[test]
fn an_index_is_sparse_only_after_most_members_have_gone() {
    let step = if cfg!(miri) { 997 } else { 13 };
    for count in (48..2_000).step_by(step) {
        let keys: Vec<String> = (0..count).map(|number| format!("{number}")).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        // One index is built over all keys, and the other one grows.
        let mut grown = index(&[]);
        for key in &keys {
            grown.push(key, key_in(&keys));
        }
        for mut index in [index(&keys), grown] {
            let mut left = count;
            while !index.is_sparse() {
                left -= 1;
                index.remove(keys[left], &[left]);
            }
            assert!((count / 8..count / 2).contains(&left), "{left} of {count} are left");
        }
    }
}

#[test]
fn the_members_with_a_key_get_a_new_one_or_join_those_that_have_it() {
    for keys in lists(LEN) {
        let Some(last) = keys.iter().rposition(|&key| key == "a") else {
            continue;
        };
        for to in ["b", "new"] {
            let mut index = index(&keys);
            index.rename(last, "a", to, key_in(&keys));
            let renamed: Vec<&str> = keys.iter().map(|&key| if key == "a" { to } else { key }).collect();
            assert_answers(&index, &renamed);
        }
    }
}

#[test]
fn another_key_with_the_same_hash_is_not_a_match() {
    let keys = ["a", "b"];
    let mut index = index(&["a"]);
    let hash = index.hash("b");
    index.table.clear();
    index.table.insert_unique(spread(hash), Slot { hash, ring: 0 }, |slot| spread(slot.hash));
    assert_eq!(index.find("b", key_in(&keys)), None);
    index.push("b", key_in(&keys));
    assert_eq!(index.find("b", key_in(&keys)), Some((1, 1)));
}

/// Keys that are equal cost as much as keys that differ: the number of keys looked at grows with the number of members.
#[test]
fn building_and_reading_look_at_each_key_a_constant_number_of_times() {
    let count = if cfg!(miri) { 200 } else { 100_000 };
    let different: Vec<String> = (0..count).map(|number| format!("key {number}")).collect();
    let different: Vec<&str> = different.iter().map(String::as_str).collect();
    for keys in [vec!["key"; count], different] {
        let looked = Cell::new(0);
        let key_of = |position| {
            looked.set(looked.get() + 1);
            key_in(&keys)(position)
        };
        let index = Index::new(keys.iter().copied(), key_of).unwrap();
        assert!(looked.get() <= count, "{seen} keys read to build", seen = looked.get());

        looked.set(0);
        for key in &keys {
            assert!(index.find(key, key_of).is_some());
        }
        // Two keys of 100,000 can share a hash of 32 bits.
        assert!(looked.get() <= count + 100, "{seen} keys read to find", seen = looked.get());
    }
}

/// A change looks at one member with the key that it is about, and at none when the key is new.
#[test]
fn a_change_does_not_look_at_other_keys() {
    let keys: Vec<String> = (0..100).map(|number| format!("key {half}", half = number / 2)).collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let looked = Cell::new(0);
    let key_of = |position| {
        looked.set(looked.get() + 1);
        key_in(&keys)(position)
    };
    let mut index = index(&keys);
    index.clone().push("key 7", key_of);
    index.clone().insert(40, "key 7", key_of);
    index.clone().insert(40, "new", key_of);
    index.rename(15, "key 7", "key 30", key_of);
    assert_eq!(looked.get(), 3);
}

#[test]
fn a_copy_changes_on_its_own() {
    let index = index(&["a", "b", "a"]);
    let mut copy = index.clone();
    copy.insert(0, "c", key_in(&["a", "b", "a"]));
    assert_answers(&index, &["a", "b", "a"]);
    assert_answers(&copy, &["c", "a", "b", "a"]);
}

#[test]
fn keys_are_the_same_only_when_every_byte_is() {
    for len in 0..40 {
        let key: String = ('0'..'X').take(len).collect();
        assert!(is_same(&key, &key.clone()));
        // The words at both ends of these two are the same.
        let (short, long) = ("a".repeat(len), "a".repeat(len + 1));
        assert!(!is_same(&short, &long) && !is_same(&long, &short));
        for changed in 0..len {
            let mut other = key.clone();
            other.replace_range(changed..=changed, "X");
            assert!(!is_same(&key, &other), "{key} and {other}");
        }
    }
}
