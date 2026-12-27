//! JSON Merge Patch, and what else changes a value at any depth.

use jstrict::{Document, Value, json};

/// The examples of RFC 7396 appendix A: the original, the patch and the result.
const STANDARD: [(&str, &str, &str); 15] = [
    (r#"{"a":"b"}"#, r#"{"a":"c"}"#, r#"{"a":"c"}"#),
    (r#"{"a":"b"}"#, r#"{"b":"c"}"#, r#"{"a":"b","b":"c"}"#),
    (r#"{"a":"b"}"#, r#"{"a":null}"#, "{}"),
    (r#"{"a":"b","b":"c"}"#, r#"{"a":null}"#, r#"{"b":"c"}"#),
    (r#"{"a":["b"]}"#, r#"{"a":"c"}"#, r#"{"a":"c"}"#),
    (r#"{"a":"c"}"#, r#"{"a":["b"]}"#, r#"{"a":["b"]}"#),
    (r#"{"a":{"b":"c"}}"#, r#"{"a":{"b":"d","c":null}}"#, r#"{"a":{"b":"d"}}"#),
    (r#"{"a":[{"b":"c"}]}"#, r#"{"a":[1]}"#, r#"{"a":[1]}"#),
    (r#"["a","b"]"#, r#"["c","d"]"#, r#"["c","d"]"#),
    (r#"{"a":"b"}"#, r#"["c"]"#, r#"["c"]"#),
    (r#"{"a":"foo"}"#, "null", "null"),
    (r#"{"a":"foo"}"#, r#""bar""#, r#""bar""#),
    (r#"{"e":null}"#, r#"{"a":1}"#, r#"{"e":null,"a":1}"#),
    ("[1,2]", r#"{"a":"b","c":null}"#, r#"{"a":"b"}"#),
    ("{}", r#"{"a":{"bb":{"ccc":null}}}"#, r#"{"a":{"bb":{}}}"#),
];

#[test]
fn a_patch_does_what_the_examples_of_the_standard_show() {
    for (original, patch, expected) in STANDARD {
        let mut from_document = Value::parse(original).unwrap();
        let mut from_value = from_document.clone();
        from_document.merge_patch(&Document::parse(patch).unwrap());
        from_value.merge_patch(&Value::parse(patch).unwrap());
        assert_eq!(from_document.to_string(), expected, "{original} with {patch}");
        assert_eq!(from_value.to_string(), expected, "{original} with {patch}");
    }
}

#[test]
fn a_patch_keeps_positions_and_adds_in_its_own_order() {
    let mut value = Value::parse(r#"{"z":1,"b":{"y":1.50,"x":2},"a":3}"#).unwrap();
    value.merge_patch(&Value::parse(r#"{"n":1,"a":4,"b":{"w":5,"x":6},"m":[null]}"#).unwrap());
    assert_eq!(value.to_string(), r#"{"z":1,"b":{"y":1.50,"x":6,"w":5},"a":4,"n":1,"m":[null]}"#);
}

#[test]
fn a_function_says_what_removes_a_member() {
    let mut value = json!({"a": 1, "b": {"c": 2, "d": 3}, "e": 4});
    let patch = json!({"a": null, "b": {"c": "gone", "d": ["gone"]}, "e": "gone", "f": {"g": "gone", "h": null}});
    value.merge_patch_with(&patch, |value| value == "gone");
    assert_eq!(value, json!({"a": null, "b": {"d": ["gone"]}, "f": {"h": null}}));
    value.merge_patch_with(&json!("gone"), |value| value == "gone");
    assert_eq!(value, json!("gone"));
}

#[test]
fn the_keys_of_every_object_are_sorted_and_duplicates_and_items_keep_their_order() {
    let mut value = Value::parse(r#"[{"b":[{"d":1,"c":{"f":1,"e":2}}],"a":2,"b":0},[2,1]]"#).unwrap();
    value.sort_all_keys();
    assert_eq!(value.to_string(), r#"[{"a":2,"b":[{"c":{"e":2,"f":1},"d":1}],"b":0},[2,1]]"#);
}

#[test]
fn the_values_of_an_object_can_be_changed_in_order_and_from_both_ends() {
    let mut value = json!({"a": 1, "b": 2, "c": 3});
    let object = value.as_object_mut().unwrap();
    let mut values = object.values_mut();
    assert_eq!(values.len(), 3);
    *values.next_back().unwrap() = 30.into();
    *values.next().unwrap() = 10.into();
    assert_eq!(values.len(), 1);
    assert_eq!(value, json!({"a": 10, "b": 2, "c": 30}));
}

#[test]
fn the_function_is_asked_once_for_each_member_in_the_order_of_the_patch() {
    let patch = json!({"a": {"b": 1, "c": null}, "d": [null], "e": 2});
    let mut asked = Vec::new();
    let mut value = json!({"e": 0, "a": {"c": 0}});
    value.merge_patch_with(&patch, |value| {
        asked.push(value.to_string());
        asked.len() % 2 == 0
    });
    assert_eq!(asked, [r#"{"b":1,"c":null}"#, "1", "null", "[null]", "2"]);
    assert_eq!(value.to_string(), r#"{"e":2,"a":{"c":null}}"#);
}
