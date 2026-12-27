//! What `json!` does with the variables in it.

use jstrict::{Array, Document, Object, Value, ValueRef, json};

/// A value of a program that has no copy, so it compiles only where it is moved.
struct Once;

impl From<Once> for Value {
    fn from(_: Once) -> Value {
        Value::from("once")
    }
}

#[test]
fn a_variable_is_moved_and_what_is_behind_a_reference_is_copied() {
    let (once, key) = (Once, String::from("a"));
    assert_eq!(json!({key: once}).to_string(), r#"{"a":"once"}"#);
    let (text, value) = (String::from("b"), Value::from(1));
    let (array, object) = (Array::from([2]), Object::from([("c", 3)]));
    let document = Document::parse("[4]").unwrap();
    let all = json!([&text, &value, &array, &object, &document, document.root(), ValueRef::from(&value)]);
    assert_eq!(all.to_string(), r#"["b",1,[2],{"c":3},[4],[4],1]"#);
    assert_eq!(json!([text, value, array, object]).to_string(), r#"["b",1,[2],{"c":3}]"#);
}
