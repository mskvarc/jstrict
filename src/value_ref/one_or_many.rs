//! The items of an array, or a value that stands for a list of one.

use crate::value_ref::{ArrayRefIter, ValueRef, View};
use core::{fmt, iter::FusedIterator};

/// The iterator of [`ValueRef::one_or_many`](crate::ValueRef::one_or_many): the items of an array, or the value itself.
///
/// ```
/// use jstrict::{ValueRef, json};
///
/// let kind = json!("Sensor");
/// assert_eq!(ValueRef::from(&kind).one_or_many().len(), 1);
/// ```
#[derive(Clone)]
pub struct ValueRefOneOrMany<'a> {
    /// What remains.
    values: Values<'a>,
}

/// Where the values come from.
#[derive(Clone)]
enum Values<'a> {
    /// The value itself, until it's returned.
    One(Option<ValueRef<'a>>),
    /// The remaining items of an array.
    Many(ArrayRefIter<'a>),
}

impl<'a> ValueRef<'a> {
    /// Iterates over the items if the value is an array, and otherwise returns the value itself as the only one.
    ///
    /// Many formats let you leave out the brackets around a single item, as JSON-LD does for `@type` and `@context`.
    /// Only the outermost array counts, so an array inside it is an item. `null` is a value like any other.
    ///
    /// ```
    /// use jstrict::{Document, ShapeError, ValueRef};
    ///
    /// fn types(entity: ValueRef<'_>) -> Result<Vec<&str>, ShapeError> {
    ///     let types = entity.get_required("type")?.one_or_many();
    ///     types.map(<&str>::try_from).collect()
    /// }
    ///
    /// let one = Document::parse(r#"{"type": "Car"}"#)?;
    /// let many = Document::parse(r#"{"type": ["Car", "Taxi"]}"#)?;
    /// assert_eq!(types(one.root())?, ["Car"]);
    /// assert_eq!(types(many.root())?, ["Car", "Taxi"]);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    #[must_use]
    pub fn one_or_many(self) -> ValueRefOneOrMany<'a> {
        ValueRefOneOrMany {
            values: match self.view() {
                View::Array(items) => Values::Many(items.iter()),
                View::Null | View::Bool(_) | View::Number(_) | View::String(_) | View::Object(_) => Values::One(Some(self)),
            },
        }
    }
}

impl fmt::Debug for ValueRefOneOrMany<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl<'a> Iterator for ValueRefOneOrMany<'a> {
    type Item = ValueRef<'a>;

    fn next(&mut self) -> Option<ValueRef<'a>> {
        match &mut self.values {
            Values::One(value) => value.take(),
            Values::Many(items) => items.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = match &self.values {
            Values::One(value) => usize::from(value.is_some()),
            Values::Many(items) => items.len(),
        };
        (left, Some(left))
    }
}

impl ExactSizeIterator for ValueRefOneOrMany<'_> {}

impl FusedIterator for ValueRefOneOrMany<'_> {}

#[cfg(test)]
mod tests {
    use crate::document::Document;
    use alloc::format;

    #[test]
    fn debug_shows_the_values_that_are_left() {
        let document = Document::parse(r#"{"many":[1,"a",[]],"one":{"b":2}}"#).unwrap();
        let mut many = document.get_required("many").unwrap().one_or_many();
        assert!(many.next().is_some());
        assert_eq!(format!("{many:?}"), r#"["a", []]"#);
        assert_eq!(format!("{:?}", document.get_required("one").unwrap().one_or_many()), r#"[{"b":2}]"#);
    }
}
