use jstrict::{Value, json};

fn main() {
    let mut value = json!([1, 2]);
    let first = value.as_array().unwrap().first();
    value = Value::Null;
    assert!(first.is_some());
    assert_eq!(value, Value::Null);
}
