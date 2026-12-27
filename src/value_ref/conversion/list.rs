//! Makes a `Vec` from an array.

use crate::{
    shape_error::ShapeError,
    value::Value,
    value_ref::{ArrayRef, ValueRef},
};
use alloc::vec::Vec;

/// Reads every item of an array into a Rust type, and stops at the first one that doesn't fit.
///
/// The items can be of your own type, or a `Vec` again. A type that contains itself recurses once per level of the
/// JSON, so limit the depth of input from outside with [`ParseOptions::max_depth`](crate::ParseOptions::max_depth).
///
/// ```
/// use jstrict::{Document, Error, ShapeError, ValueRef};
///
/// struct Line {
///     item: String,
///     quantity: u32,
/// }
///
/// impl TryFrom<ValueRef<'_>> for Line {
///     type Error = ShapeError;
///
///     fn try_from(line: ValueRef<'_>) -> Result<Line, ShapeError> {
///         Ok(Line {
///             item: line.read_required("item")?,
///             quantity: line.read_required("quantity")?,
///         })
///     }
/// }
///
/// let order = Document::parse(r#"{"lines": [{"item": "a7", "quantity": 2}], "tags": ["new"]}"#)?;
/// let lines: Vec<Line> = order.read_required("lines")?;
/// let tags: Vec<&str> = order.read_optional("tags")?.unwrap_or_default();
/// assert_eq!((lines.len(), tags), (1, vec!["new"]));
/// # Ok::<(), Error>(())
/// ```
impl<'a, T> TryFrom<ValueRef<'a>> for Vec<T>
where
    T: TryFrom<ValueRef<'a>>,
    T::Error: From<ShapeError>,
{
    type Error = T::Error;

    fn try_from(value: ValueRef<'a>) -> Result<Vec<T>, T::Error> {
        ArrayRef::try_from(value)?.iter().map(T::try_from).collect()
    }
}

/// Same as from a [`ValueRef`].
impl<'a, T> TryFrom<&'a Value> for Vec<T>
where
    T: TryFrom<ValueRef<'a>>,
    T::Error: From<ShapeError>,
{
    type Error = T::Error;

    fn try_from(value: &'a Value) -> Result<Vec<T>, T::Error> {
        ValueRef::from(value).try_into()
    }
}

/// The items of an array, whatever their kind, for you to look at one by one.
///
/// ```
/// use jstrict::{Document, Kind, ValueRef};
///
/// let doc = Document::parse(r#"{"parts": [7, "a", null]}"#)?;
/// let parts: Vec<ValueRef> = doc.read_required("parts")?;
/// assert_eq!(parts.last().map(|part| part.kind()), Some(Kind::Null));
/// # Ok::<(), jstrict::Error>(())
/// ```
impl<'a> TryFrom<ValueRef<'a>> for Vec<ValueRef<'a>> {
    type Error = ShapeError;

    fn try_from(value: ValueRef<'a>) -> Result<Vec<ValueRef<'a>>, ShapeError> {
        Ok(ArrayRef::try_from(value)?.iter().collect())
    }
}

/// Same as from a [`ValueRef`].
impl<'a> TryFrom<&'a Value> for Vec<ValueRef<'a>> {
    type Error = ShapeError;

    fn try_from(value: &'a Value) -> Result<Vec<ValueRef<'a>>, ShapeError> {
        ValueRef::from(value).try_into()
    }
}

/// Copies the items of an array, whatever their kind. To move them out of a [`Value`], use
/// `Array::try_from(value)?.into_vec()`.
///
/// ```
/// use jstrict::{Document, Value, json};
///
/// let doc = Document::parse(r#"{"parts": [7, "a", null]}"#)?;
/// let mut parts: Vec<Value> = doc.read_required("parts")?;
/// parts.retain(|part| !part.is_null());
/// assert_eq!(parts, [json!(7), json!("a")]);
/// # Ok::<(), jstrict::Error>(())
/// ```
impl TryFrom<ValueRef<'_>> for Vec<Value> {
    type Error = ShapeError;

    fn try_from(value: ValueRef<'_>) -> Result<Vec<Value>, ShapeError> {
        Ok(ArrayRef::try_from(value)?.iter().map(Value::from).collect())
    }
}

/// Same as from a [`ValueRef`].
impl TryFrom<&Value> for Vec<Value> {
    type Error = ShapeError;

    fn try_from(value: &Value) -> Result<Vec<Value>, ShapeError> {
        ValueRef::from(value).try_into()
    }
}

#[cfg(test)]
mod tests {
    use crate::{document::Document, kind::Kind, number::Number, shape_error::ShapeErrorKind, value::Value, value_ref::ValueRef};
    use alloc::{vec, vec::Vec};

    #[test]
    fn a_list_is_read_up_to_the_first_item_that_does_not_fit() {
        let document = Document::parse("[[1, 2.0], [], [3, -4, null]]").unwrap();
        let items: Vec<ValueRef<'_>> = document.root().try_into().unwrap();
        assert_eq!(Vec::<u8>::try_from(items[0]), Ok(vec![1, 2]));
        assert_eq!(Vec::<u8>::try_from(items[1]), Ok(vec![]));
        let error = Vec::<Vec<u8>>::try_from(document.root()).unwrap_err();
        assert_eq!(
            (error.kind(), error.number().map(Number::as_str)),
            (ShapeErrorKind::UnrepresentableNumber, Some("-4"))
        );
        assert_eq!(error.location().map(|at| at.path_in(document.source())).as_deref(), Some("/2/1"));
    }

    #[test]
    fn a_list_of_json_takes_items_of_any_kind() {
        let value = Value::parse(r#"[null,true,7,"a",[],{"b":1.50}]"#).unwrap();
        let references = Vec::<ValueRef<'_>>::try_from(&value).unwrap();
        let copies = Vec::<Value>::try_from(&value).unwrap();
        assert_eq!(
            references.iter().map(|item| item.kind()).collect::<Vec<_>>(),
            [Kind::Null, Kind::Bool, Kind::Number, Kind::String, Kind::Array, Kind::Object]
        );
        assert!(copies.iter().zip(&references).all(|(copy, item)| copy.is_identical(*item)));
    }

    #[test]
    fn what_is_no_array_is_no_list() {
        let value = Value::from("a");
        let errors = [
            Vec::<&str>::try_from(&value).unwrap_err(),
            Vec::<ValueRef<'_>>::try_from(&value).unwrap_err(),
            Vec::<Value>::try_from(&value).unwrap_err(),
        ];
        for error in errors {
            assert_eq!((error.expected(), error.found()), (Some(Kind::Array), Some(Kind::String)));
        }
    }
}
