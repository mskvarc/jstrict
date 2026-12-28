//! The array of a value.

mod into_iter;

pub use crate::value::array::into_iter::ArrayIntoIter;

use crate::{
    block::Block,
    memory::NoMemory,
    value::{Value, list::List, nesting},
};
use alloc::vec::Vec;
use core::{
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

/// The items of a JSON array.
///
/// It dereferences to `[Value]`, so you can read, index, sort and change the items as in any slice. Its own methods are
/// those of `Vec` that change the length. They have the same names and do the same, and they take anything that
/// converts into a [`Value`].
///
/// ```
/// use jstrict::{Array, Value};
///
/// let mut tags = Array::new();
/// tags.push("new");
/// tags.extend(["paid", "sent"]);
/// assert_eq!(tags.len(), 3);
/// assert_eq!(tags.first().and_then(Value::as_str), Some("new"));
///
/// let squares: Array = (1..=3).map(|n| n * n).collect();
/// assert_eq!(squares, Array::from([1, 4, 9]));
/// ```
///
/// `Display` writes compact JSON, and `{:#}` indents it. Other flags have no effect. `==` and `Hash` work as for
/// [`Value`].
pub struct Array {
    /// The items.
    items: List<Value>,
}

impl Array {
    /// Creates an empty array.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// const NONE: Array = Array::new();
    /// assert!(NONE.is_empty());
    /// ```
    #[must_use]
    pub const fn new() -> Array {
        Array { items: List::new() }
    }

    /// Creates an empty array with space for at least `capacity` items.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids = Array::with_capacity(2);
    /// ids.push(1);
    /// ids.push(2);
    /// assert_eq!(ids.len(), 2);
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the space would take more than `isize::MAX` bytes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Array {
        Array::from(Vec::with_capacity(capacity))
    }

    /// Reserves space for at least `additional` more items.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids = Array::new();
    /// ids.reserve(100);
    /// ids.extend(0..100);
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the space would take more than `isize::MAX` bytes.
    pub fn reserve(&mut self, additional: usize) {
        self.items.lend().reserve(additional);
    }

    /// Appends an item.
    ///
    /// ```
    /// use jstrict::{Array, json};
    ///
    /// let mut items = Array::new();
    /// items.push(true);
    /// items.push(json!({"id": 7}));
    /// assert_eq!(items.to_string(), r#"[true,{"id":7}]"#);
    /// ```
    pub fn push(&mut self, value: impl Into<Value>) {
        self.items.lend_to_grow().push(value.into());
    }

    /// Removes the last item and returns it, or `None` if the array is empty.
    ///
    /// ```
    /// use jstrict::{Array, Value};
    ///
    /// let mut ids: Array = [1, 2].into_iter().collect();
    /// assert_eq!(ids.pop(), Some(Value::from(2)));
    /// assert_eq!(ids.len(), 1);
    /// ```
    pub fn pop(&mut self) -> Option<Value> {
        self.items.pop().map(Value::settle)
    }

    /// Inserts an item at `index` and moves the later ones back.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids: Array = [1, 3].into_iter().collect();
    /// ids.insert(1, 2);
    /// assert_eq!(ids.to_string(), "[1,2,3]");
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if `index` is greater than the number of items.
    pub fn insert(&mut self, index: usize, value: impl Into<Value>) {
        self.items.lend_to_grow().insert(index, value.into());
    }

    /// Removes the item at `index` and returns it. The later items move forward.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids: Array = [1, 2, 3].into_iter().collect();
    /// ids.remove(0);
    /// assert_eq!(ids.to_string(), "[2,3]");
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if there's no item at `index`.
    pub fn remove(&mut self, index: usize) -> Value {
        self.items.remove(index).map(Value::settle).unwrap_or_default()
    }

    /// Removes the item at `index` and returns it. The last item takes its place.
    ///
    /// This moves a single item, while [`remove`](Array::remove) moves all the later ones.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids: Array = [1, 2, 3].into_iter().collect();
    /// ids.swap_remove(0);
    /// assert_eq!(ids.to_string(), "[3,2]");
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if there's no item at `index`.
    pub fn swap_remove(&mut self, index: usize) -> Value {
        let last = self.items.len().saturating_sub(1);
        self.items.as_mut_slice().swap(index, last);
        self.items.pop().map(Value::settle).unwrap_or_default()
    }

    /// Keeps the first `len` items and drops the rest.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids: Array = (0..10).collect();
    /// ids.truncate(2);
    /// assert_eq!(ids.to_string(), "[0,1]");
    /// ```
    pub fn truncate(&mut self, len: usize) {
        self.items.lend().truncate(len);
    }

    /// Drops all items.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let mut ids: Array = (0..10).collect();
    /// ids.clear();
    /// assert!(ids.is_empty());
    /// ```
    pub fn clear(&mut self) {
        self.items.lend().clear();
    }

    /// Keeps the items for which `keep` returns true, in order, and drops the rest.
    ///
    /// ```
    /// use jstrict::{Array, json};
    ///
    /// let mut items: Array = [json!(1), json!(null), json!(2)].into_iter().collect();
    /// items.retain(|item| !item.is_null());
    /// assert_eq!(items.to_string(), "[1,2]");
    /// ```
    pub fn retain(&mut self, keep: impl FnMut(&Value) -> bool) {
        self.items.lend().retain(keep);
    }

    /// Returns the items as a `Vec`.
    ///
    /// ```
    /// use jstrict::Array;
    ///
    /// let ids: Array = (0..3).collect();
    /// assert_eq!(ids.into_vec().len(), 3);
    /// ```
    #[must_use]
    pub fn into_vec(self) -> Vec<Value> {
        self.items.into_vec()
    }

    /// Returns an array whose items lie in a block.
    ///
    /// # Safety
    ///
    /// As for `List::frozen`.
    #[expect(unsafe_code, reason = "a block is filled before there's a list of it")]
    #[inline]
    pub(super) unsafe fn frozen(items: NonNull<Value>, count: usize, block: Block) -> Array {
        Array {
            // SAFETY: as the caller promises.
            items: unsafe { List::frozen(items, count, block) },
        }
    }

    /// Whether both arrays have the same items in the same place.
    #[inline]
    pub(crate) fn is_same_place(&self, other: &Array) -> bool {
        self.items.is_same_place(&other.items)
    }

    /// Returns the number of bytes of everything in the array if it's known.
    pub(crate) fn size(&self) -> Option<usize> {
        self.items.size_when_frozen()
    }

    /// Moves the items out of their block, as `List::leave_block` does.
    ///
    /// # Safety
    ///
    /// As for `List::leave_block`.
    #[expect(unsafe_code, reason = "the items don't become owners by this")]
    pub(super) unsafe fn leave_block(&mut self) -> Result<(), NoMemory> {
        // SAFETY: as the caller promises.
        unsafe { self.items.leave_block() }
    }

    /// Returns the list of the items.
    #[inline]
    pub(super) fn list(&self) -> &List<Value> {
        &self.items
    }

    /// Drops the last item, for [`release`](crate::value::nesting::release).
    pub(super) fn drop_last(&mut self) {
        self.items.pop();
    }

    /// Returns an array of its own with a copy of the items, or `None` if one of them has parts.
    pub(super) fn copy_of_flat_items(&self) -> Option<Array> {
        self.items.copy_of_flat_parts().map(|items| Array { items })
    }

    /// Returns a second array with the same items, if they're frozen.
    pub(super) fn share(&self) -> Option<Array> {
        self.items.share().map(|items| Array { items })
    }
}

impl Clone for Array {
    fn clone(&self) -> Array {
        nesting::clone_array(self)
    }
}

impl Default for Array {
    fn default() -> Array {
        Array::new()
    }
}

impl Deref for Array {
    type Target = [Value];

    #[inline]
    fn deref(&self) -> &[Value] {
        self.items.as_slice()
    }
}

impl DerefMut for Array {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Value] {
        self.items.as_mut_slice()
    }
}

impl AsRef<[Value]> for Array {
    fn as_ref(&self) -> &[Value] {
        self
    }
}

impl AsMut<[Value]> for Array {
    fn as_mut(&mut self) -> &mut [Value] {
        self
    }
}

/// Moves the list as it is, and [`into_vec`](Array::into_vec) returns it again. To convert a `Vec` of another type,
/// collect it or turn it into a [`Value`].
impl From<Vec<Value>> for Array {
    fn from(items: Vec<Value>) -> Array {
        Array { items: List::from_vec(items) }
    }
}

impl<T: Into<Value>, const N: usize> From<[T; N]> for Array {
    fn from(items: [T; N]) -> Array {
        items.into_iter().collect()
    }
}

impl From<Array> for Vec<Value> {
    fn from(array: Array) -> Vec<Value> {
        array.into_vec()
    }
}

/// Collects anything that converts into a [`Value`].
///
/// Iterating over a slice gives you references, and a reference to an integer or a `bool` doesn't convert into a
/// [`Value`], so use `iter().copied()` for those. If you write an `impl From<&MyStruct> for Value`, which doesn't need
/// serde, you can collect your own type too, and pass a reference to it to `push`, `insert` and [`json!`](crate::json).
///
/// ```
/// use jstrict::{Array, Value, json};
///
/// struct Point {
///     x: i32,
///     y: i32,
/// }
///
/// impl From<&Point> for Value {
///     fn from(point: &Point) -> Value {
///         json!({"x": point.x, "y": point.y})
///     }
/// }
///
/// let ids: &[u32] = &[7, 8];
/// let ids: Array = ids.iter().copied().collect();
/// assert_eq!(ids.to_string(), "[7,8]");
///
/// let points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
/// let points: Array = points.iter().collect();
/// assert_eq!(points.to_string(), r#"[{"x":1,"y":2},{"x":3,"y":4}]"#);
/// ```
impl<T: Into<Value>> FromIterator<T> for Array {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Array {
        Array::from(items.into_iter().map(Into::into).collect::<Vec<_>>())
    }
}

impl<T: Into<Value>> Extend<T> for Array {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        self.items.lend_to_grow().extend(items.into_iter().map(Into::into));
    }
}
