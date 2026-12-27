//! Merge patches against the function of RFC 7396 section 2, on random values and on hostile ones.

use std::{
    env,
    time::{Duration, Instant},
};

use jstrict::{Document, Object, Value, ValueRef, View};
use jstrict_oracles::pairs::{Random, pair};

/// The function as it stands in the RFC. It goes by the last member with a key where the target has several, and removes all
/// of them. `removes` says which value of a patch removes a member, and that is null in the RFC.
fn merge_patch(target: Option<Value>, patch: ValueRef<'_>, removes: fn(ValueRef<'_>) -> bool) -> Value {
    let View::Object(members) = patch.view() else {
        return patch.to_value();
    };
    let mut target = target.and_then(|target| Object::try_from(target).ok()).unwrap_or_default();
    for (key, value) in members {
        if removes(value) {
            target.remove_all(key);
        } else {
            let patched = merge_patch(target.get_last(key).cloned(), value, removes);
            *target.get_last_or_insert_with(key, || Value::Null) = patched;
        }
    }
    target.into()
}

#[test]
fn a_random_patch_does_what_the_function_of_the_rfc_does() {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(20_000);
    let mut random = Random::new(21);
    for _ in 0..cases {
        let (target, _) = pair(&mut |bound| random.below(bound));
        let (left, right) = pair(&mut |bound| random.below(bound));
        // A patch that is close to the target, and one that isn't.
        for (target, patch) in [(&left, &right), (&target, &left)] {
            let patch = Document::parse(patch).unwrap();
            let rules: [fn(ValueRef<'_>) -> bool; 3] = [|value| value.is_null(), |value| value == true, |_| false];
            for removes in rules {
                let mut patched = Value::parse(target).unwrap();
                let expected = merge_patch(Some(patched.clone()), patch.root(), removes);
                patched.merge_patch_with(&patch, removes);
                assert!(patched.is_identical(&expected), "{target} with {patch}: {patched} and not {expected}");
            }
            let (mut patched, mut by_null) = (Value::parse(target).unwrap(), Value::parse(target).unwrap());
            patched.merge_patch(&patch);
            by_null.merge_patch_with(&patch, ValueRef::is_null);
            assert!(patched.is_identical(&by_null), "{target} with {patch}");
        }
    }
}

/// Every one of these would take minutes if a member of the patch cost more than itself.
#[test]
fn hostile_patches_take_time_for_their_length() {
    const MANY: usize = 100_000;
    let start = Instant::now();
    let object = |member: &dyn Fn(usize) -> String| format!("{{{}}}", (0..MANY).map(member).collect::<Vec<_>>().join(","));
    let nested = |inner: &str| r#"{"a":"#.repeat(MANY) + inner + &"}".repeat(MANY);
    let shapes = [
        (
            object(&|number| format!("\"{number}\":0")),
            object(&|number| format!("\"{}\":null", MANY - 1 - number)),
            "{}".to_owned(),
        ),
        (object(&|_| r#""a":0"#.to_owned()), object(&|_| r#""a":null"#.to_owned()), "{}".to_owned()),
        (
            object(&|_| r#""a":0"#.to_owned()),
            r#"{"b":{"c":null}}"#.to_owned(),
            object(&|_| r#""a":0"#.to_owned()).replace("0}", "0,\"b\":{}}"),
        ),
        ("{}".to_owned(), object(&|number| format!("\"a\":{number}")), format!("{{\"a\":{}}}", MANY - 1)),
        ("null".to_owned(), object(&|_| r#""a":{"b":null}"#.to_owned()), r#"{"a":{}}"#.to_owned()),
        (nested(r#"{"b":1}"#), nested(r#"{"b":null}"#), nested("{}")),
        ("1".to_owned(), nested("null"), r#"{"a":"#.repeat(MANY - 1) + "{}" + &"}".repeat(MANY - 1)),
    ];
    for (target, patch, expected) in shapes {
        let mut value = Value::parse(&target).unwrap();
        value.merge_patch(&Document::parse(&patch).unwrap());
        assert!(value.is_identical(&Document::parse(&expected).unwrap()), "{target:.40} with {patch:.40}");
        value.sort_all_keys();
    }
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
}
