//! An array in a loop: its items by reference, or on their way out.

use crate::value::{
    Array,
    Value,
    list::{List, Parts},
};
use core::{fmt, iter::FusedIterator, slice};

impl IntoIterator for Array {
    type Item = Value;
    type IntoIter = ArrayIntoIter;

    fn into_iter(self) -> ArrayIntoIter {
        ArrayIntoIter::new(self.items)
    }
}

impl<'a> IntoIterator for &'a Array {
    type Item = &'a Value;
    type IntoIter = slice::Iter<'a, Value>;

    fn into_iter(self) -> slice::Iter<'a, Value> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Array {
    type Item = &'a mut Value;
    type IntoIter = slice::IterMut<'a, Value>;

    fn into_iter(self) -> slice::IterMut<'a, Value> {
        self.iter_mut()
    }
}

/// An iterator that moves the items out of an [`Array`], in order.
///
/// ```
/// use jstrict::{Array, Str};
///
/// let names: Array = ["Ada", "Grace"].into_iter().collect();
/// let names: Vec<Str> = names
///     .into_iter()
///     .filter_map(|name| name.try_into().ok())
///     .collect();
/// assert_eq!(names, ["Ada", "Grace"]);
/// ```
#[derive(Clone)]
pub struct ArrayIntoIter {
    /// The remaining items.
    items: Parts<Value>,
}

impl ArrayIntoIter {
    /// Starts before the first and behind the last item of `items`.
    pub(super) fn new(items: List<Value>) -> ArrayIntoIter {
        ArrayIntoIter { items: Parts::new(items) }
    }
}

impl fmt::Debug for ArrayIntoIter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.items.as_slice()).finish()
    }
}

impl Iterator for ArrayIntoIter {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        self.items.next().map(Value::settle)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.items.as_slice().len();
        (left, Some(left))
    }
}

impl DoubleEndedIterator for ArrayIntoIter {
    fn next_back(&mut self) -> Option<Value> {
        self.items.next_back().map(Value::settle)
    }
}

impl ExactSizeIterator for ArrayIntoIter {}

impl FusedIterator for ArrayIntoIter {}
