//! The JSON Patch tests. Their `test` operations say which values are equal by RFC 6902 section 4.6.

use serde_json::Value;

use crate::{
    files::{below, fetched, json_below},
    verdicts::{Verdicts, equal},
};

/// The records of both files whose operations are all tests with a value.
const CASES: usize = 17;

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = fetched("json-patch") else { return };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(3, 0);
}

#[test]
fn values_are_equal_as_the_suite_says() {
    let Some(directory) = fetched("json-patch") else { return };
    let mut cases = 0;
    for file in below(&directory).unwrap().into_iter().filter(|file| file.name.ends_with("tests.json")) {
        let records: Vec<Value> = serde_json::from_slice(&file.text).unwrap();
        for record in &records {
            let patch = record["patch"].as_array().unwrap();
            // An operation of another kind would change the document, and one without a value is no patch.
            if patch.is_empty() || !patch.iter().all(|operation| operation["op"] == "test" && operation.get("value").is_some()) {
                continue;
            }
            cases += 1;
            let holds = patch.iter().all(|operation| {
                let place = record["doc"].pointer(operation["path"].as_str().unwrap());
                place.is_some_and(|value| equal(value, &operation["value"]))
            });
            assert_eq!(holds, record.get("error").is_none(), "{}: {record}", file.name);
        }
    }
    assert_eq!(cases, CASES);
}
