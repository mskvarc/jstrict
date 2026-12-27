//! JSON Pointer (RFC 6901) in a value.

use crate::{pointer, shape_error::ShapeError, value::Value};

impl Value {
    /// Returns the value that a JSON Pointer (RFC 6901) leads to.
    ///
    /// Each step of a pointer comes after a slash, and it's the key of a member or the index of an item, counted from
    /// 0. In a key, `~` is written as `~0` and a slash as `~1`. The empty pointer leads to the value you call it on.
    ///
    /// [`Location::path_in`](crate::Location::path_in) and the [`path`](crate::iter::ValueRefWalk::path) of a walk give
    /// you such pointers.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let order = json!({"items": [{"price": 5}, {"price": 7}]});
    /// assert_eq!(*order.pointer("/items/1/price")?, json!(7));
    /// assert!(order.pointer("/items/2").is_err());
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::pointer`](crate::ValueRef::pointer).
    pub fn pointer(&self, pointer: &str) -> Result<&Value, ShapeError> {
        let mut steps = pointer::steps(pointer).ok_or_else(|| ShapeError::invalid_pointer(pointer))?;
        steps.try_fold(self, |value, step| match value {
            Value::Array(items) => {
                let item = pointer::index(&step).and_then(|index| items.get(index));
                item.ok_or_else(|| ShapeError::missing_item(&step, None))
            }
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => value.get_required(&step),
        })
    }

    /// Same as [`pointer`](Value::pointer), but lets you change the value.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut order = json!({"items": [{"price": 5}]});
    /// *order.pointer_mut("/items/0/price")? = 6.into();
    /// assert_eq!(order, json!({"items": [{"price": 6}]}));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::pointer`](crate::ValueRef::pointer).
    pub fn pointer_mut(&mut self, pointer: &str) -> Result<&mut Value, ShapeError> {
        let mut steps = pointer::steps(pointer).ok_or_else(|| ShapeError::invalid_pointer(pointer))?;
        steps.try_fold(self, |value, step| match value {
            Value::Array(items) => {
                let item = pointer::index(&step).and_then(|index| items.get_mut(index));
                item.ok_or_else(|| ShapeError::missing_item(&step, None))
            }
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => value.get_required_mut(&step),
        })
    }
}
