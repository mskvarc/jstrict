//! Sorts the keys of every object in a value.

use crate::value::Value;
use alloc::vec::Vec;

/// Whether the value is an array or an object.
fn is_container(value: &Value) -> bool {
    match value {
        Value::Array(_) | Value::Object(_) => true,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

impl Value {
    /// Sorts the members of every object in the value by the code points of their keys, however deep the object is.
    ///
    /// It does what [`Object::sort_keys`](crate::Object::sort_keys) does for each object. Members with the same key
    /// keep their order, and so do the items of an array. To get a text to sign or to hash, use
    /// [`canonical`](crate::canonical), which has its own order.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut order = json!({"items": [{"price": 5, "id": 7}], "at": 12});
    /// order.sort_all_keys();
    /// assert_eq!(
    ///     order.to_string(),
    ///     r#"{"at":12,"items":[{"id":7,"price":5}]}"#
    /// );
    /// ```
    #[doc(alias = "sort_all_objects")]
    pub fn sort_all_keys(&mut self) {
        let mut containers = Vec::from([self]);
        while let Some(container) = containers.pop() {
            match container {
                Value::Array(items) => containers.extend(items.iter_mut().filter(|item| is_container(item))),
                Value::Object(object) => {
                    object.sort_keys();
                    containers.extend(object.values_mut().filter(|value| is_container(value)));
                }
                Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
            }
        }
    }
}
