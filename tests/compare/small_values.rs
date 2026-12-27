//! Every pair of small values. Random pairs are seldom close to each other, and these are the closest that there are.

use std::collections::HashMap;

use jstrict::canonical;
use jstrict_oracles::{equality::equal_texts, subject::SUBJECT};

use crate::{have_one_hash, value};

/// Leaves: two spellings of one number, another number, a string with the text of the number, and two strings with an escape.
const LEAVES: [&str; 7] = ["1", "1.0", "0", "\"1\"", "null", r#""\n""#, r#""\t""#];

/// Every array of up to two items and every object of up to two members with one of two keys, over `parts`, and every object of
/// three members over the first `few` of them.
fn containers(parts: &[String], few: usize) -> Vec<String> {
    let mut all = vec!["[]".to_owned(), "{}".to_owned()];
    let members = |parts: &[String]| -> Vec<String> { parts.iter().flat_map(|part| [format!("\"a\":{part}"), format!("\"b\":{part}")]).collect() };
    let (one, some) = (members(parts), members(&parts[..few.min(parts.len())]));
    all.extend(parts.iter().map(|part| format!("[{part}]")));
    all.extend(one.iter().map(|member| format!("{{{member}}}")));
    for (first, second) in parts.iter().flat_map(|first| parts.iter().map(move |second| (first, second))) {
        all.push(format!("[{first},{second}]"));
    }
    for (first, second) in one.iter().flat_map(|first| one.iter().map(move |second| (first, second))) {
        all.push(format!("{{{first},{second}}}"));
    }
    for first in &some {
        for (second, third) in some.iter().flat_map(|second| some.iter().map(move |third| (second, third))) {
            all.push(format!("{{{first},{second},{third}}}"));
        }
    }
    all
}

/// Values of up to three levels.
fn values() -> Vec<String> {
    let leaves = LEAVES.map(str::to_owned).to_vec();
    let flat = containers(&leaves, 3);
    // A few of each shape go into the next level: empty ones, a single part, two parts, and two members with one key.
    let inner: Vec<_> = [
        "[]",
        "{}",
        "[1]",
        "[1.0]",
        "{\"a\":1}",
        "{\"a\":1,\"a\":0}",
        "{\"a\":0,\"a\":1.0}",
        "{\"a\":1,\"b\":0}",
        "{\"b\":0,\"a\":1}",
    ]
    .map(str::to_owned)
    .to_vec();
    assert!(inner.iter().all(|text| flat.contains(text)));
    let deep = containers(&inner, 5);
    [leaves, flat, deep].concat()
}

#[test]
fn every_pair_of_small_values_is_equal_as_the_reference_says() {
    let texts = values();
    assert!(texts.len() > 1_000, "{}", texts.len());
    // Comparing each with each through every entry point takes some seconds in a build that is not optimised.
    let step = if cfg!(debug_assertions) { 23 } else { 1 };
    for (number, left) in texts.iter().enumerate() {
        for right in texts.iter().skip(number % step).step_by(step) {
            let expected = equal_texts(left.as_bytes(), right.as_bytes());
            assert_eq!((SUBJECT.equal)(left.as_bytes(), right.as_bytes()), expected, "{left} == {right}");
        }
    }
}

/// RFC 8785 gives equal values one text and different ones different texts, as long as no key is there twice and every number
/// is a double. So the canonical form sorts the values into the same classes as `==`.
#[test]
fn values_are_equal_when_their_canonical_forms_are() {
    let mut classes: HashMap<String, Vec<String>> = HashMap::new();
    for text in values() {
        if let Ok(form) = canonical::to_string(&value(&text)) {
            classes.entry(form).or_default().push(text);
        }
    }
    assert!(classes.values().any(|class| class.len() > 3));
    let firsts: Vec<_> = classes.values().map(|class| value(&class[0])).collect();
    for class in classes.values() {
        for other in class {
            assert_eq!(value(&class[0]), value(other));
            assert!(have_one_hash(&value(&class[0]), &value(other)), "{} and {other}", class[0]);
        }
        assert_eq!(firsts.iter().filter(|first| **first == value(&class[0])).count(), 1, "{}", class[0]);
    }
}
