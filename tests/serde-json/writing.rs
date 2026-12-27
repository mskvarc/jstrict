//! What both crates write.

use std::collections::BTreeMap;

use jstrict::{to_string, to_value};
use serde::{Serialize, Serializer};
use toml::value::Datetime;

use crate::has_arbitrary_precision;

/// What `serde_json` writes for `value`.
fn theirs(value: &(impl Serialize + ?Sized)) -> String {
    serde_json::to_string(value).unwrap()
}

/// What `serde_json` writes for the value that it makes of `value`.
fn their_value(value: &(impl Serialize + ?Sized)) -> Option<String> {
    serde_json::to_value(value).ok().map(|value| value.to_string())
}

/// A map with these members, in this order.
struct Members<K, const N: usize>([(K, u8); N]);

impl<K: Serialize, const N: usize> Serialize for Members<K, N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(key, value)| (key, value)))
    }
}

/// Arrays inside of each other.
struct Deep(usize);

impl Serialize for Deep {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.checked_sub(1).map(Deep))
    }
}

#[test]
fn a_float_that_is_no_number_is_an_error() {
    for float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(to_string(&float).is_err());
        assert_eq!(theirs(&float), "null");
    }
}

#[test]
fn a_float_has_the_text_of_ecmascript() {
    let floats = [1.0, 1e16, -0.0, 1e-6, 0.1, 1e21];
    assert_eq!(to_string(&floats).unwrap(), "[1,10000000000000000,-0,0.000001,0.1,1e+21]");
    assert_eq!(theirs(&floats), "[1.0,1e+16,-0.0,1e-6,0.1,1e+21]");
}

#[test]
fn a_key_has_the_text_of_its_float() {
    assert_eq!(to_string(&Members([(1.0, 0)])).unwrap(), r#"{"1":0}"#);
    assert_eq!(theirs(&Members([(1.0, 0)])), r#"{"1.0":0}"#);
}

#[test]
fn a_date_of_toml_is_an_error() {
    let date: Datetime = "1979-05-27".parse().unwrap();
    assert!(to_value(&date).is_err());
    assert_eq!(theirs(&date), r#"{"$__toml_private_datetime":"1979-05-27"}"#);
}

#[test]
fn a_type_stops_at_128_levels() {
    assert!(to_string(&Deep(127)).is_ok() && to_string(&Deep(128)).is_err());
    assert_eq!(theirs(&Deep(300)).len(), 602);
}

#[test]
fn a_value_keeps_both_members_with_one_key() {
    let twice = Members([("a", 1), ("a", 2)]);
    assert_eq!(to_value(&twice).unwrap().to_string(), r#"{"a":1,"a":2}"#);
    assert_eq!(their_value(&twice).as_deref(), Some(r#"{"a":2}"#));
    assert_eq!(
        (to_string(&twice).unwrap(), theirs(&twice)),
        (r#"{"a":1,"a":2}"#.into(), r#"{"a":1,"a":2}"#.into())
    );
}

#[test]
fn a_single_has_its_own_shortest_text() {
    assert_eq!(to_value(&0.1_f32).unwrap().to_string(), "0.1");
    let text = if has_arbitrary_precision() { "0.1" } else { "0.10000000149011612" };
    assert_eq!(their_value(&0.1_f32).as_deref(), Some(text));
}

#[test]
fn a_value_has_integers_of_any_length() {
    let text = u128::MAX.to_string();
    assert_eq!(to_value(&u128::MAX).unwrap().to_string(), text);
    assert_eq!(their_value(&u128::MAX), has_arbitrary_precision().then_some(text));
}

/// Types that both crates write in the same way, without a float that is a whole number among them.
#[test]
fn every_other_type_is_written_in_the_same_way() {
    #[derive(Serialize)]
    struct Nothing;

    #[derive(Serialize)]
    enum Shape {
        Empty,
        One(i8),
        Two(char, Option<u8>),
        Named { a: &'static str },
    }

    fn assert_same(value: &impl Serialize) {
        assert_eq!(to_string(value).unwrap(), theirs(value));
    }

    assert_same(&(true, i64::MIN, u64::MAX, i128::MIN, u128::MAX, 'é', (), None::<u8>, Nothing));
    assert_same(&"\u{0}\u{8}\t\n\u{b}\u{c}\r\u{1f}\"\\/\u{7f}\u{2028}é𝄞");
    assert_same(&[Shape::Empty, Shape::One(-1), Shape::Two('a', Some(1)), Shape::Named { a: "b" }]);
    assert_same(&BTreeMap::from([(1_u8, vec![0.5, 1.5]), (2, vec![])]));
    assert_same(&(
        Members([(false, 0)]),
        Members([(i64::MIN, 0)]),
        Members([('c', 0)]),
        Members([(Shape::Empty, 0)]),
    ));
    assert_same(&Members([(Some("a"), 0)]));
    let none = Members([(None::<u8>, 0)]);
    assert!(to_string(&none).is_err() && serde_json::to_string(&none).is_err());
}
