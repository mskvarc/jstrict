//! The storage of an array.

use crate::value::{Value, nesting};
use alloc::vec::Vec;
use core::{
    mem,
    ops::{Deref, DerefMut},
};

/// The items of an array, as a `Vec` that is copied and dropped without recursion.
#[derive(Default)]
pub(super) struct Items {
    /// The items.
    list: Vec<Value>,
}

impl Items {
    /// Wraps the items of `list`.
    pub(super) const fn new(list: Vec<Value>) -> Items {
        Items { list }
    }

    /// Returns the items as a `Vec`.
    pub(super) fn into_list(mut self) -> Vec<Value> {
        mem::take(&mut self.list)
    }

    /// Copies the items, but leaves each deep container empty.
    pub(super) fn outline(&self) -> Items {
        Items::new(self.list.iter().map(nesting::outline).collect())
    }
}

impl Clone for Items {
    fn clone(&self) -> Items {
        let mut copy = self.outline();
        nesting::fill(self.list.iter(), copy.list.iter_mut());
        copy
    }
}

impl Drop for Items {
    fn drop(&mut self) {
        nesting::release(self.list.iter_mut());
    }
}

impl Deref for Items {
    type Target = Vec<Value>;

    fn deref(&self) -> &Vec<Value> {
        &self.list
    }
}

impl DerefMut for Items {
    fn deref_mut(&mut self) -> &mut Vec<Value> {
        &mut self.list
    }
}
