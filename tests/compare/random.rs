//! Random pairs of values against slow references.

use std::env;

use jstrict::{Object, RawValue, Value, ValueRef, View};
use jstrict_oracles::{
    equality,
    layout::{Layout, write},
    pairs::{Random, pair},
    reference::read,
    subject::SUBJECT,
};

use crate::{have_one_hash, value};

/// The number of random pairs.
fn pairs() -> u32 {
    env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(2_000)
}

/// Calls `check` with random pairs of texts.
fn for_random_pairs(seed: u64, mut check: impl FnMut(&str, &str)) {
    let mut random = Random::new(seed);
    for _ in 0..pairs() {
        let (left, right) = pair(&mut |bound| random.below(bound));
        check(&left, &right);
    }
}

/// `==` by the words of RFC 6902 section 4.6, with a partner of its own for each member. It tries each pairing.
fn matches(left: ValueRef<'_>, right: ValueRef<'_>) -> bool {
    match (left.view(), right.view()) {
        (View::Array(left), View::Array(right)) => left.len() == right.len() && left.iter().zip(right).all(|(left, right)| matches(left, right)),
        (View::Object(left), View::Object(right)) => pairs_up(&left.iter().collect::<Vec<_>>(), &right.iter().collect::<Vec<_>>()),
        (left, right) => left == right,
    }
}

/// Whether each member of `left` has a partner of its own in `right`, and the other way round.
fn pairs_up(left: &[(&str, ValueRef<'_>)], right: &[(&str, ValueRef<'_>)]) -> bool {
    let Some(((key, value), left)) = left.split_first() else {
        return right.is_empty();
    };
    (0..right.len()).any(|place| {
        let (other, partner) = right[place];
        let rest = [&right[..place], &right[place + 1..]].concat();
        *key == other && matches(*value, partner) && pairs_up(left, &rest)
    })
}

/// The number of members of the largest object in a value.
fn largest_object(value: ValueRef<'_>) -> usize {
    match value.view() {
        View::Array(items) => items.iter().map(largest_object).max().unwrap_or_default(),
        View::Object(object) => object
            .iter()
            .map(|(_, value)| largest_object(value))
            .chain([object.len()])
            .max()
            .unwrap_or_default(),
        View::Null | View::Bool(_) | View::Number(_) | View::String(_) => 0,
    }
}

#[test]
fn values_are_equal_as_the_references_say_and_equal_ones_have_one_hash() {
    for_random_pairs(1, |left, right| {
        let equal = equality::equal_texts(left.as_bytes(), right.as_bytes()).unwrap();
        assert_eq!((SUBJECT.equal)(left.as_bytes(), right.as_bytes()), Some(equal), "{left} == {right}");
        let (left, right) = (value(left), value(right));
        assert!(!equal || have_one_hash(&left, &right), "{left} and {right}");
        // Trying every pairing takes exponential time.
        if largest_object(ValueRef::from(&left)) < 5 {
            assert_eq!(matches(ValueRef::from(&left), ValueRef::from(&right)), equal, "{left} == {right}");
        }
    });
}

#[test]
fn values_are_identical_when_their_compact_texts_are() {
    let mut identical = 0;
    for_random_pairs(2, |left, right| {
        let text = |text: &str| write(&read(text.as_bytes()).unwrap().events, Layout::Compact).unwrap();
        let (compact, other) = (text(left), text(right));
        let (left, right) = (value(left), value(right));
        assert_eq!(left.is_identical(&right), compact == other, "{compact} and {other}");
        assert!(left.is_identical(&value(&compact)), "{compact}");
        assert!(!left.is_identical(&right) || left == right, "{compact}");
        identical += u32::from(compact == other);
    });
    assert!(identical > pairs() / 100, "{identical} pairs are identical");
}

#[test]
fn a_value_equal_to_two_others_makes_them_equal() {
    let mut random = Random::new(3);
    let mut triples = 0;
    for _ in 0..pairs() {
        // The same first value with two different second ones.
        let seed = random.below(1 << 30);
        let another = |changed: u64| {
            let (mut first, mut second) = (Random::new(u64::try_from(seed).unwrap()), Random::new(changed));
            let mut chosen = 0;
            pair(&mut |bound| {
                chosen += 1;
                if chosen < 40 { first.below(bound) } else { second.below(bound) }
            })
        };
        let ((left, one), (right, other)) = (another(1), another(2));
        let values = [left, one, right, other].map(|text| value(&text));
        for first in &values {
            assert_eq!(first, first);
            for second in values.iter().filter(|second| first == *second) {
                for third in values.iter().filter(|third| second == third) {
                    assert_eq!(first, third);
                    triples += 1;
                }
            }
        }
    }
    assert!(triples > 5 * pairs(), "{triples}");
}

/// `sort_keys` changes the order and nothing else.
#[test]
fn sorted_keys_leave_an_equal_object() {
    for_random_pairs(4, |left, _| {
        let Ok(object) = Object::try_from(value(left)) else { return };
        let mut sorted = object.clone();
        sorted.sort_keys();
        assert!(sorted.keys().is_sorted());
        assert!(sorted == object && have_one_hash(&sorted, &Value::from(object)), "{left}");
    });
}

#[test]
fn two_texts_are_equivalent_if_their_values_are_equal() {
    for_random_pairs(3, |left, right| {
        let (one, other) = (value(left), value(right));
        let [raw, other_raw] = [left, right].map(|text| RawValue::parse(text).unwrap());
        assert_eq!(raw.is_equivalent(other_raw), one == other, "{left} and {right}");
        assert_eq!(other_raw.is_equivalent(raw), one == other, "{left} and {right}");
    });
}
