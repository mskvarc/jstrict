//! A list as a `Vec`, for whatever makes it longer.

use crate::value::list::{Length, List, Part};
use alloc::vec::Vec;
use core::{
    mem,
    ops::{Deref, DerefMut},
};

/// The parts of a list as a `Vec`. They go back to the list when this is dropped, also if somebody panics before that.
pub(in crate::value) struct Lent<'l, T: Part, L: Length> {
    /// The list, which is empty meanwhile.
    list: &'l mut List<T, L>,
    /// Its parts.
    parts: Vec<T>,
}

impl<'l, T: Part, L: Length> Lent<'l, T, L> {
    /// Takes the parts of `list`. If they have to move for that, there's space for `spare` more.
    #[inline]
    pub(super) fn new(list: &'l mut List<T, L>, spare: usize) -> Lent<'l, T, L> {
        let parts = mem::replace(list, List::new()).into_vec_with(spare);
        Lent { list, parts }
    }
}

impl<T: Part, L: Length> Deref for Lent<'_, T, L> {
    type Target = Vec<T>;

    #[inline]
    fn deref(&self) -> &Vec<T> {
        &self.parts
    }
}

impl<T: Part, L: Length> DerefMut for Lent<'_, T, L> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.parts
    }
}

impl<T: Part, L: Length> Drop for Lent<'_, T, L> {
    #[inline]
    fn drop(&mut self) {
        *self.list = List::from_vec(mem::take(&mut self.parts));
    }
}
