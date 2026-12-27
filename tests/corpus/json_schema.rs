//! The JSON Schema test suite. The cases of `const`, `enum` and `uniqueItems` say which values are equal.

use serde_json::Value;

use crate::{
    files::{fetched, json_below},
    verdicts::{Verdicts, equal},
};

/// The cases of the schemas that have nothing but one of the three keywords.
const CASES: [(&str, usize); 3] = [("const", 59), ("enum", 54), ("uniqueItems", 53)];

/// Keywords that say nothing about the instance.
const COMMENTS: [&str; 3] = ["$schema", "$comment", "description"];

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = fetched("json-schema") else { return };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(93, 0);
}

#[test]
fn values_are_equal_as_the_suite_says() {
    let Some(directory) = fetched("json-schema/validation/tests") else { return };
    let mut counts = CASES.map(|(keyword, _)| (keyword, 0));
    for file in &json_below(&directory).unwrap() {
        let suite: Value = serde_json::from_slice(&file.text).unwrap();
        for group in suite["tests"].as_array().unwrap() {
            let Some((keyword, wanted)) = only_keyword(&group["schema"]) else { continue };
            let Some((_, count)) = counts.iter_mut().find(|(name, _)| *name == keyword) else {
                continue;
            };
            for case in group["tests"].as_array().unwrap() {
                *count += 1;
                assert_eq!(
                    Some(is_valid(keyword, wanted, &case["data"])),
                    case["valid"].as_bool(),
                    "{}: {} {}",
                    file.name,
                    group["schema"],
                    case["data"]
                );
            }
        }
    }
    assert_eq!(counts, CASES);
}

/// Whether an instance is valid under one of the keywords of [`CASES`].
fn is_valid(keyword: &str, wanted: &Value, instance: &Value) -> bool {
    match keyword {
        "const" => equal(wanted, instance),
        "enum" => wanted.as_array().unwrap().iter().any(|value| equal(value, instance)),
        _ => *wanted == Value::Bool(false) || !has_equal_items(instance),
    }
}

/// The keyword of a schema that has only one, and its value.
fn only_keyword(schema: &Value) -> Option<(&str, &Value)> {
    let mut keywords = schema.as_object()?.iter().filter(|(name, _)| !COMMENTS.contains(&name.as_str()));
    let (name, value) = keywords.next()?;
    keywords.next().is_none().then_some((name, value))
}

/// Whether an instance is an array with two equal items.
fn has_equal_items(instance: &Value) -> bool {
    instance.as_array().is_some_and(|items| {
        items
            .iter()
            .enumerate()
            .any(|(index, item)| items.iter().skip(index + 1).any(|other| equal(item, other)))
    })
}
