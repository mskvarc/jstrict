//! JSON Pointers against the words of RFC 6901, on random values and on hostile ones.

use std::{
    env,
    time::{Duration, Instant},
};

use jstrict::{Document, ShapeErrorKind, Value};
use jstrict_oracles::{
    event::repeats_a_key,
    pairs::{Random, pair},
    pointer::values_at,
    reference::read,
};

/// What a random pointer is put together from: the keys of the random values, indices, and what isn't a pointer.
const STEPS: [&str; 14] = [
    "/a",
    "/b",
    "/",
    "/a longer key \n",
    "/0",
    "/1",
    "/2",
    "/-",
    "/00",
    "/01",
    "/~0",
    "/~",
    "a",
    "/+1",
];

#[test]
fn a_random_pointer_leads_to_what_the_words_of_the_rfc_name() {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(2_000);
    let mut random = Random::new(31);
    for _ in 0..cases {
        let (text, _) = pair(&mut |bound| random.below(bound));
        let repeats = repeats_a_key(&read(text.as_bytes()).unwrap().events);
        let (document, mut value) = (Document::parse(&text).unwrap(), Value::parse(&text).unwrap());
        for _ in 0..8 {
            let pointer: String = (0..random.below(5)).map(|_| STEPS[random.below(STEPS.len())]).collect();
            let named = values_at(document.root(), &pointer);
            match document.pointer(&pointer) {
                Ok(found) => {
                    assert_eq!(named.len(), 1, "{pointer} in {text}");
                    assert_eq!(found.location(), named[0].location(), "{pointer} in {text}");
                    assert!(value.pointer(&pointer).unwrap().is_identical(found));
                    assert!(value.pointer_mut(&pointer).unwrap().is_identical(found));
                }
                Err(error) => {
                    assert!(
                        named.is_empty() || repeats && error.kind() == ShapeErrorKind::DuplicateKey,
                        "{pointer} in {text}: {error}"
                    );
                    assert_eq!(value.pointer(&pointer).unwrap_err().kind(), error.kind());
                    assert_eq!(value.pointer_mut(&pointer).unwrap_err().kind(), error.kind());
                }
            }
        }
    }
}

#[test]
fn a_walk_gives_the_key_the_depth_and_the_way_back_of_every_value() {
    let mut random = Random::new(32);
    for _ in 0..2_000 {
        let (text, _) = pair(&mut |bound| random.below(bound));
        let repeats = repeats_a_key(&read(text.as_bytes()).unwrap().events);
        let document = Document::parse(&text).unwrap();
        let mut walk = document.walk();
        while let Some(value) = walk.next() {
            let path = walk.path();
            assert_eq!(walk.depth(), path.matches('/').count(), "{path} in {text}");
            let last = path.rsplit_once('/').map(|(_, last)| last.replace("~1", "/").replace("~0", "~"));
            assert!(walk.key().is_none_or(|key| last.as_deref() == Some(key)), "{path} in {text}");
            if !repeats {
                assert_eq!(document.pointer(&path).unwrap().location(), value.location());
            }
        }
    }
}

/// Every one of these would take minutes if a step cost more than itself and the items in front of it.
#[test]
fn long_pointers_are_followed_in_time_for_their_length() {
    const MANY: usize = 100_000;
    let start = Instant::now();
    let nested = |before: &str, after: &str| before.repeat(MANY) + "1" + &after.repeat(MANY);
    for (text, step) in [(nested(r#"{"a":"#, "}"), "/a"), (nested("[", "]"), "/0"), (nested(r#"{"~/":"#, "}"), "/~0~1")] {
        let (document, mut value) = (Document::parse(&text).unwrap(), Value::parse(&text).unwrap());
        let pointer = step.repeat(MANY);
        assert!(document.pointer(&pointer).unwrap() == 1 && *value.pointer(&pointer).unwrap() == 1);
        *value.pointer_mut(&pointer).unwrap() = Value::Null;
        assert!(document.pointer(&(pointer.clone() + step)).is_err() && value.pointer(&pointer).unwrap().is_null());
        let mut walk = document.walk();
        assert!(walk.nth(MANY).is_some_and(|number| number == 1));
        assert_eq!((walk.depth(), walk.path()), (MANY, pointer));
        assert!(walk.next().is_none());
    }
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
}
