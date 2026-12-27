//! What the other crates keep, refuse and call equal, for the versions that this package pins.
//!
//! What a parser refuses is in its list of departures, which has tests of its own. `serde_json` is built with features here
//! that change what it keeps, so only what holds with and without them is tested for it. jstrict 0.16 is built
//! without its canonical form.

use std::thread;

use jstrict::{Value, canonical};
use jstrict_0_16::{BorrowUnordered, Parse, Value as Old};
use simd_json::{OwnedValue, prelude::Writable, to_owned_value};

/// The value of `serde_json` for a text.
fn serde(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// The value of simd-json for a text.
fn simd(text: &str) -> OwnedValue {
    to_owned_value(&mut text.as_bytes().to_vec()).unwrap()
}

/// The value of jstrict 0.16 for a text.
fn old(text: &str) -> Old {
    Old::parse_str(text).unwrap().0
}

/// The value of jstrict for a text.
fn new(text: &str) -> Value {
    Value::parse(text).unwrap()
}

/// An object with `members` members, whose last one repeats the key of the first.
fn repeated(members: usize) -> String {
    let members: Vec<_> = (0..members).map(|member| format!(r#""k{}":{member}"#, member % (members - 1))).collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn every_crate_refuses_what_the_grammar_does_not_allow() {
    for text in ["[1,]", "[1] // one", "[01]", "[NaN]", "\"a\tb\"", "\u{feff}[]", r#"["\uD800"]"#, "[1] [2]"] {
        assert!(Value::parse(text).is_err(), "{text}");
        assert!(serde_json::from_str::<serde_json::Value>(text).is_err(), "{text}");
        assert!(to_owned_value(&mut text.as_bytes().to_vec()).is_err(), "{text}");
        #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
        assert!(sonic_rs::from_str::<sonic_rs::Value>(text).is_err(), "{text}");
    }
}

#[test]
fn serde_json_keeps_the_last_of_two_members_and_reads_127_levels() {
    assert_eq!(serde(r#"{"a":1,"a":2}"#).to_string(), r#"{"a":2}"#);
    let nested = |levels: usize| "[".repeat(levels) + &"]".repeat(levels);
    assert!(serde_json::from_str::<serde_json::Value>(&nested(127)).is_ok());
    assert!(serde_json::from_str::<serde_json::Value>(&nested(128)).is_err());
}

#[test]
fn simd_json_keeps_the_members_of_an_object_of_up_to_32() {
    assert_eq!(simd(&repeated(32)).encode(), repeated(32));
    let kept = Value::parse(simd(&repeated(33)).encode()).unwrap();
    assert_eq!(kept.as_object().map(jstrict::Object::len), Some(32));
    assert_eq!(kept.get_required("k0").unwrap().as_number().unwrap().to_u64(), Some(32));
    assert_eq!(simd("[1.0,1e2,0.10,-0]").encode(), "[1.0,100.0,0.1,0]");
}

#[cfg(all(target_endian = "little", target_pointer_width = "64"))]
#[test]
fn sonic_rs_keeps_members_and_respells_numbers() {
    let sonic = |text: &str| sonic_rs::from_str::<sonic_rs::Value>(text).unwrap();
    assert_eq!(sonic(&repeated(40)).to_string(), repeated(40));
    assert_eq!(sonic("[1.0,1e2,0.10,-0]").to_string(), "[1.0,100.0,0.1,0.0]");
    assert_eq!(sonic("[123456789012345678901234567890]").to_string(), "[1.2345678901234568e+29]");
    assert_ne!(sonic("1"), sonic("1.0"));
    assert_eq!(sonic("0.1"), sonic("0.10000000000000000001"));
    assert_eq!(sonic(r#"{"a":1,"b":2}"#), sonic(r#"{"b":2,"a":1}"#));
    assert_ne!(sonic(r#"{"a":1,"a":2}"#), sonic(r#"{"a":2,"a":1}"#));
}

#[test]
fn the_crates_call_different_values_equal() {
    assert_ne!(serde("1"), serde("1.0"));
    assert_ne!(simd("1"), simd("1.0"));
    assert_eq!(new("1"), new("1.0"));
    assert_eq!(simd("0.1"), simd("0.10000000000000000001"));
    assert_ne!(new("0.1"), new("0.10000000000000000001"));
    let (first, second) = (r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#);
    assert_eq!(serde(first), serde(second));
    assert_eq!(simd(first), simd(second));
    assert_eq!(new(first), new(second));
    let (first, second) = (r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#);
    assert_ne!(serde(first), serde(second));
    assert_ne!(simd(first), simd(second));
    assert_eq!(new(first), new(second));
}

#[test]
fn jstrict_0_16_gives_other_answers() {
    let (first, second) = (r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#);
    assert_ne!(old(first), old(second));
    assert_eq!(old(first).as_unordered(), old(second).as_unordered());
    assert_ne!(old("1"), old("1.0"));
    let (first, second) = (r#"{"a":1,"a":1,"a":2}"#, r#"{"a":1,"a":2,"a":2}"#);
    assert_eq!(old(first).as_unordered(), old(second).as_unordered());
    assert_ne!(new(first), new(second));

    let number = |text: &str| old(text).as_number().and_then(jstrict_0_16::Number::as_i64);
    assert_eq!((number("1e3"), number("1.0")), (None, None));
    assert_eq!(new("1e3").as_number().and_then(jstrict::Number::to_i64), Some(1000));

    assert_eq!(jstrict_0_16::NumberBuf::try_from(1e16).unwrap().as_str(), "1e16");
    assert_eq!(jstrict::NumberBuf::try_from(1e16).unwrap().as_str(), "10000000000000000");
}

#[test]
fn a_deep_value_is_copied_and_has_a_canonical_form() {
    let text = "[".repeat(100_000) + &"]".repeat(100_000);
    let check = move || {
        let value = new(&text);
        let copy = value.clone();
        assert_eq!(copy, value);
        assert_eq!(canonical::to_string(&copy).unwrap(), text);
    };
    // 0.16 needs far more stack than this for as many levels.
    thread::Builder::new().stack_size(256 * 1024).spawn(check).unwrap().join().unwrap();
}
