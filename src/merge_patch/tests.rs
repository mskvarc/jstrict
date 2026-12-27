use crate::{
    document::Document,
    value::{Object, Value},
    value_ref::{ValueRef, View},
};
use alloc::{format, string::String, vec::Vec};

/// The function of RFC 7396 section 2 as it stands there, for values without duplicate keys.
fn by_the_letter(target: Option<Value>, patch: ValueRef<'_>) -> Value {
    let View::Object(members) = patch.view() else {
        return patch.to_value();
    };
    let mut target = target.and_then(|target| Object::try_from(target).ok()).unwrap_or_default();
    for (key, value) in members {
        if value.is_null() {
            target.remove_all(key);
        } else {
            let known = target.get_last(key).cloned();
            target.insert(key, by_the_letter(known, value));
        }
    }
    target.into()
}

/// Every pair of these, so each kind meets each other kind at several depths.
#[test]
fn it_does_what_the_function_of_the_standard_does() {
    let texts = [
        "null",
        "1",
        "[null,{\"a\":null}]",
        "{}",
        r#"{"a":null}"#,
        r#"{"a":1,"b":[1]}"#,
        r#"{"b":{"a":null,"c":{}},"a":{"a":2}}"#,
        r#"{"a":{"a":{"b":null,"a":1}},"b":null,"c":"x"}"#,
        r#"{"c":{"c":{"c":{"c":null}}},"a":[]}"#,
    ];
    for target in texts {
        for patch in texts {
            let patch = Document::parse(patch).unwrap();
            let mut patched = Value::parse(target).unwrap();
            let expected = by_the_letter(Some(patched.clone()), patch.root());
            patched.merge_patch(&patch);
            assert!(patched.is_identical(&expected), "{target} with {patch}: {patched} and not {expected}");
        }
    }
}

#[test]
fn a_patch_of_any_depth_is_applied() {
    let levels = if cfg!(miri) { 500 } else { 100_000 };
    let nested = |inner: &str| format!("{}{inner}{}", "{\"a\":".repeat(levels), "}".repeat(levels));
    let mut value = Value::parse(nested(r#"{"b":1,"c":2}"#)).unwrap();
    value.merge_patch(&Document::parse(nested(r#"{"c":null,"d":3}"#)).unwrap());
    assert_eq!(value.to_string(), nested(r#"{"b":1,"d":3}"#));
}

#[test]
fn the_function_is_asked_about_members_and_not_about_the_patch_or_items() {
    let patch = Document::parse(r#"{"a":{"b":null,"c":[true]},"d":1}"#).unwrap();
    let mut asked = Vec::new();
    Value::Null.merge_patch_with(&patch, |value| {
        asked.push(value.to_string());
        false
    });
    assert_eq!(asked, [r#"{"b":null,"c":[true]}"#, "null", "[true]", "1"]);
}

/// Each case has the value, the patch and the result.
#[test]
fn duplicate_keys_have_an_answer() {
    for (value, patch, expected) in [
        (r#"{"a":1}"#, r#"{"a":2,"a":3}"#, r#"{"a":3}"#),
        (r#"{"a":1}"#, r#"{"a":2,"a":null}"#, "{}"),
        (r#"{"a":1}"#, r#"{"a":null,"a":2}"#, r#"{"a":2}"#),
        (r#"{"a":{"x":1}}"#, r#"{"a":null,"a":{"y":2}}"#, r#"{"a":{"y":2}}"#),
        (r#"{"a":{"x":1}}"#, r#"{"a":{"y":2},"a":{"z":3}}"#, r#"{"a":{"x":1,"y":2,"z":3}}"#),
        (r#"{"a":1,"b":2,"a":3}"#, r#"{"a":4}"#, r#"{"a":1,"b":2,"a":4}"#),
        (r#"{"a":1,"b":2,"a":3}"#, r#"{"a":null}"#, r#"{"b":2}"#),
        (r#"{"a":1,"b":2,"a":3}"#, r#"{"a":null,"a":4}"#, r#"{"b":2,"a":4}"#),
        (r#"{"a":1,"b":2}"#, r#"{"a":null,"a":4,"a":null,"a":5,"c":0}"#, r#"{"b":2,"a":5,"c":0}"#),
        // The object that the first member has patched is gone when the last one comes.
        (r#"{"a":{"x":1}}"#, r#"{"a":{"y":2},"a":null,"a":{"z":3}}"#, r#"{"a":{"z":3}}"#),
        (r#"{"a":{"x":1}}"#, r#"{"a":{"y":{}},"a":7,"a":{"y":{"z":3}}}"#, r#"{"a":{"y":{"z":3}}}"#),
        (
            r#"{"a":{"x":{"k":1}}}"#,
            r#"{"a":{"x":{"l":2}},"a":{"x":{"k":null}}}"#,
            r#"{"a":{"x":{"l":2}}}"#,
        ),
    ] {
        let mut patched = Value::parse(value).unwrap();
        patched.merge_patch(&Value::parse(patch).unwrap());
        assert_eq!(patched.to_string(), expected, "{value} with {patch}");
    }
}

/// With a pass over the object for each member that goes, this would take minutes.
#[test]
fn many_members_go_in_one_pass() {
    let count = if cfg!(miri) { 300 } else { 200_000 };
    let members = |value: &str| (0..count).map(|key| format!("\"k{key}\":{value}")).collect::<Vec<_>>().join(",");
    let mut value = Value::parse(format!("{{{},\"stays\":1}}", members("0"))).unwrap();
    value.merge_patch(&Document::parse(format!("{{{}}}", members("null"))).unwrap());
    assert_eq!(value.to_string(), r#"{"stays":1}"#);
}

/// Each member of the patch opens the same large object. With a pass over the object for each, this would take minutes.
#[test]
fn an_object_that_a_patch_opens_many_times_is_gone_through_once() {
    let count = if cfg!(miri) { 100 } else { 100_000 };
    let members = |member: &dyn Fn(usize) -> String| (0..count).map(member).collect::<Vec<_>>().join(",");
    let mut value = Value::parse(format!("{{\"a\":{{{},\"stays\":1}}}}", members(&|key| format!("\"k{key}\":0")))).unwrap();
    let patch = Document::parse(format!("{{{}}}", members(&|key| format!("\"a\":{{\"k{key}\":null}}")))).unwrap();
    value.merge_patch(&patch);
    assert_eq!(value.to_string(), r#"{"a":{"stays":1}}"#);
    // Every second member brings back what the one in front of it has removed.
    let patch = Document::parse(format!("{{{}}}", members(&|key| format!("\"a\":{}", if key % 2 == 0 { "null" } else { "0" })))).unwrap();
    value.merge_patch(&patch);
    assert_eq!(value.to_string(), r#"{"a":0}"#);
}
