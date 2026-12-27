//! A type that is written into a raw value.

use jstrict::{ErrorKind, RawValue, Value, to_raw_value, to_string};
use std::collections::BTreeMap;

#[test]
fn a_raw_value_has_the_text_that_the_type_is_written_as() {
    let map = BTreeMap::from([("a", vec![1.5, 2.0]), ("\n", vec![])]);
    let raw = to_raw_value(&map).unwrap();
    assert_eq!(raw.as_str(), to_string(&map).unwrap());
    assert_eq!(raw.as_str(), r#"{"\n":[],"a":[1.5,2]}"#);
    assert!(RawValue::parse(raw.as_str()).is_ok());
    let value = Value::parse("[1.50, null]").unwrap();
    assert_eq!(to_raw_value(&value).unwrap().as_str(), "[1.50,null]");
    assert_eq!(to_raw_value(&*to_raw_value(&value).unwrap()).unwrap().as_str(), "[1.50,null]");
    assert_eq!(to_raw_value("x").unwrap().as_str(), "\"x\"");
}

#[test]
fn a_type_that_is_no_json_is_the_error_of_a_text() {
    let error = to_raw_value(&[f64::NAN]).unwrap_err();
    assert_eq!((error.kind(), Some(&error)), (ErrorKind::NonFinite, to_string(&[f64::NAN]).err().as_ref()));
}
