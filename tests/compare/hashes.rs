//! That the hashes of different values differ.
//!
//! The hash of an object is made of the hashes of its members without their order. So an exclusive or, a sum of weak hashes
//! or a hash without a secret would let somebody choose many objects with one hash.

use std::{
    collections::HashSet,
    hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash, Hasher, RandomState},
};

use jstrict::Value;

use crate::value;

/// Asserts that all these texts have hashes of their own. Two of 65,536 hashes of 64 bits are the same once in eight billion
/// runs.
fn assert_all_differ(texts: impl IntoIterator<Item = String>) {
    let (hasher, mut seen) = (RandomState::new(), HashSet::new());
    for text in texts {
        assert!(seen.insert(hasher.hash_one(value(&text))), "{text}");
    }
}

#[test]
fn members_do_not_cancel_each_other_out() {
    assert_all_differ(
        [
            "{}",
            "[]",
            "[[]]",
            "[{}]",
            "[[],[]]",
            "null",
            "[null]",
            "[null,null]",
            "false",
            "true",
            "0",
            "\"\"",
            "\"0\"",
            r#"{"a":1}"#,
            r#"{"a":1,"a":1}"#,
            r#"{"b":1,"b":1}"#,
            r#"{"a":1,"a":1,"a":1}"#,
            r#"{"a":1,"b":2}"#,
            r#"{"a":2,"b":1}"#,
            r#"{"a":{"b":1}}"#,
            r#"{"b":{"a":1}}"#,
            r#"{"a":{},"b":{"c":1}}"#,
            r#"{"a":{"c":1},"b":{}}"#,
            r#"{"a":[{},{}]}"#,
            r#"{"a":[{}],"b":[{}]}"#,
            r#"[["a",1]]"#,
        ]
        .map(str::to_owned),
    );
}

/// Every way to put `count` arrays beside and into each other.
fn nestings(count: usize) -> Vec<String> {
    if count == 0 {
        return vec![String::new()];
    }
    let with_first = |inside: usize| {
        let behind = nestings(count - 1 - inside);
        nestings(inside).into_iter().flat_map(move |first| {
            let join = |rest: &String| format!("[{first}]{}{rest}", if rest.is_empty() { "" } else { "," });
            behind.iter().map(join).collect::<Vec<_>>()
        })
    };
    (0..count).flat_map(with_first).collect()
}

/// An array and the same items beside it differ in the length alone.
#[test]
fn arrays_with_the_same_items_on_other_levels_have_hashes_of_their_own() {
    let nestings: Vec<_> = nestings(8).iter().map(|inside| format!("[{inside}]")).collect();
    assert_eq!(nestings.len(), 1430);
    assert_all_differ(nestings.iter().cloned());
    assert_all_differ(nestings.iter().map(|array| format!("{{\"a\":{array}}}")));
    assert_all_differ(["[[1],2]", "[[1,2]]", "[[],1,2]", "[1,[2]]", "[1,2]"].map(str::to_owned));
}

/// Every way to split sixteen members over two objects, and to give eight members one of four values.
#[test]
fn many_similar_objects_have_hashes_of_their_own() {
    assert_all_differ((0..1 << 16).map(|split: u32| {
        let side = |wanted| {
            let members: Vec<_> = (0..16).filter(|bit| split >> bit & 1 == wanted).map(|bit| format!("\"{bit}\":0")).collect();
            format!("{{{}}}", members.join(","))
        };
        format!("[{},{}]", side(0), side(1))
    }));
    assert_all_differ((0..1 << 16).map(|values: u32| {
        let members: Vec<_> = (0..8).map(|member| format!("\"{member}\":{}", values >> (2 * member) & 3)).collect();
        format!("{{{}}}", members.join(","))
    }));
}

#[test]
fn the_bits_of_a_hash_are_spread() {
    let hasher = RandomState::new();
    // The low and the high bits, which a hash table takes apart.
    for shift in [0, 57] {
        let mut counts = [0_u32; 128];
        for number in 0..12_800 {
            let hash = hasher.hash_one(value(&format!("{{\"id\":{number}}}")));
            counts[usize::try_from(hash >> shift & 127).unwrap()] += 1;
        }
        assert!(counts.iter().all(|count| (40..=180).contains(count)), "{counts:?}");
    }
}

/// A hasher that writes down what it gets, for a look at what does not depend on the hasher of the caller.
#[derive(Clone, Default)]
struct Written(u64, Vec<u8>);

impl Hasher for Written {
    fn write(&mut self, bytes: &[u8]) {
        self.1.extend(bytes);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// The hashes of members would be the same for everybody without the seed of the caller, and whoever knows them can look for
/// objects with the same sum.
#[test]
fn an_object_writes_something_else_for_each_seed() {
    let written = |seed, text| {
        let mut state = Written(seed, Vec::new());
        value(text).hash(&mut state);
        state.1
    };
    let (object, turned) = (r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#);
    let all: HashSet<_> = (0..1000).map(|seed| written(seed, object)).collect();
    assert_eq!(all.len(), 1000);
    assert_eq!(written(7, object), written(7, turned));
    assert_eq!(written(7, "[1,[\"a\"]]"), written(8, "[1,[\"a\"]]"));
}

/// A hasher that starts from 0 has no seed, and still its zeros may not make the hashes of short members alike.
#[test]
fn small_objects_write_something_else_each_for_a_hasher_that_gives_zero() {
    let characters = [" ", "!", "0", "a", "\\u0000", "\u{e9}"];
    let pairs = characters.iter().flat_map(|first| characters.map(|second| format!("{first}{second}")));
    let keys: Vec<_> = pairs.chain(characters.map(str::to_owned)).chain([String::new()]).collect();
    let mut seen = HashSet::new();
    for key in &keys {
        for inside in ["null", "false", "true", "0", "1", "\"\"", "\" \"", "[]", "{}", "[0]", "[null]"] {
            let text = format!("{{\"{key}\":{inside}}}");
            let mut state = Written(0, Vec::new());
            value(&text).hash(&mut state);
            assert!(seen.insert(state.1), "{text}");
        }
    }
    assert_eq!(seen.len(), 43 * 11);
}

#[test]
fn a_hasher_without_a_seed_gives_a_value_the_same_hash_every_time() {
    let hasher = BuildHasherDefault::<DefaultHasher>::default();
    let hash = |text| hasher.hash_one(value(text));
    assert_eq!(hash(r#"[{"a":{"b":[]},"c":1e2}]"#), hash(r#"[{"c":100,"a":{"b":[]}}]"#));
    let twice = |value: &Value| {
        let mut state = hasher.build_hasher();
        value.hash(&mut state);
        value.hash(&mut state);
        state.finish()
    };
    assert_ne!(twice(&value("{}")), hash("{}"));
}
