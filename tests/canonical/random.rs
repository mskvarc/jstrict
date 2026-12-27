//! Random values against a reference that follows the words of RFC 8785.

use std::env;

use jstrict::{Object, Value, canonical};
use jstrict_oracles::{
    canonical::canonical,
    equality::equal_texts,
    pairs::{Random, pair},
    reference::read,
    subject::SUBJECT,
};

/// The number of random pairs.
fn pairs() -> u32 {
    env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(2_000)
}

/// The canonical form of a text by the reference, and after a check, by jstrict.
fn canonical_text(text: &str) -> Option<String> {
    let expected = canonical(&read(text.as_bytes()).unwrap().events);
    assert_eq!((SUBJECT.canonical)(text.as_bytes()), expected, "{text}");
    expected
}

#[test]
fn equal_values_have_one_canonical_form() {
    let mut random = Random::new(1);
    let (mut same, mut refused) = (0, 0);
    for _ in 0..pairs() {
        let (left, right) = pair(&mut |bound| random.below(bound));
        let (canonical, other) = (canonical_text(&left), canonical_text(&right));
        if equal_texts(left.as_bytes(), right.as_bytes()).unwrap() {
            assert_eq!(canonical, other, "{left} and {right}");
            same += 1;
        }
        refused += u32::from(canonical.is_none());
    }
    assert!(
        same > pairs() / 5 && (pairs() / 5..pairs() * 4 / 5).contains(&refused),
        "{same} equal, {refused} refused"
    );
}

/// Keys from characters on both sides of the surrogates, where the order of UTF-16 is not that of UTF-8.
#[test]
fn keys_have_the_order_of_their_utf_16_code_units() {
    let characters = [
        'a',
        '\u{7f}',
        '\u{e9}',
        '\u{d7ff}',
        '\u{e000}',
        '\u{ffff}',
        '\u{10000}',
        '\u{1f600}',
        '\u{10ffff}',
    ];
    let mut random = Random::new(2);
    for _ in 0..pairs() {
        let count = [4, 7, 9][random.below(3)];
        let members = (0..random.below(60)).map(|number| {
            let key: String = (0..random.below(5)).map(|_| characters[random.below(count)]).collect();
            (format!("{key}{number}"), number)
        });
        let object: Object = members.collect();
        let mut keys: Vec<_> = object.keys().map(str::to_owned).collect();
        keys.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));
        let sorted = Value::parse(canonical::to_string(&object).unwrap()).unwrap();
        assert!(sorted.as_object().unwrap().keys().eq(keys));
    }
}
