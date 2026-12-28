//! A member of an object as it's stored, and the number of them.

use crate::value::{
    Str,
    Value,
    list::{Length, Part},
    nesting,
};

/// A member of an object.
///
/// The builder writes the key and then the value behind it, so the order of the fields is fixed.
#[derive(Clone)]
#[repr(C)]
pub(crate) struct Member {
    /// The key.
    pub(super) key: Str,
    /// The value.
    pub(super) value: Value,
}

impl Member {
    /// Returns the key.
    pub(crate) fn key(&self) -> &Str {
        &self.key
    }

    /// Returns the value.
    pub(crate) fn value(&self) -> &Value {
        &self.value
    }

    /// Returns the key and the value for changes. A new key has to have the same text, because an index doesn't notice.
    pub(crate) fn parts_mut(&mut self) -> (&mut Str, &mut Value) {
        (&mut self.key, &mut self.value)
    }
}

impl Part for Member {
    #[inline]
    fn owners(&self) -> usize {
        self.key.text().owners() + self.value.owners()
    }

    #[inline]
    fn is_flat(&self) -> bool {
        self.value.is_flat()
    }

    #[inline]
    fn is_bare(&self) -> bool {
        self.key.text().is_short() && self.value.is_bare()
    }

    fn release(parts: &mut [Member]) {
        nesting::release(parts.iter_mut().map(|member| &mut member.value));
    }
}

/// The number of members, which is never more than `u32::MAX`.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Count {
    /// The number.
    count: u32,
    /// A byte that is always the same. The other values of it tell the kinds of a [`Value`] apart, so that one has no
    /// size beside its object.
    place: Place,
}

/// The place of the object among the variants of a [`Value`], counted from 0.
///
/// The compiler takes the numbers in front of this one for the other variants, in their order. Then the byte is the
/// place of the variant itself, and a `match` on a value compares it as it is. With any other number here, each `match`
/// has to work the place out first.
#[derive(Clone, Copy)]
#[repr(u8)]
enum Place {
    /// The only value.
    Object = 5,
}

impl Length for Count {
    const ZERO: Count = Count {
        count: 0,
        place: Place::Object,
    };
    #[inline]
    fn get(self) -> usize {
        self.count as usize
    }
    /// # Panics
    ///
    /// Panics if there are more than `u32::MAX`.
    #[inline]
    fn of(count: usize) -> Count {
        let number = u32::try_from(count);
        assert!(number.is_ok(), "an object holds at most {max} members", max = u32::MAX);
        Count {
            count: number.unwrap_or(0),
            place: Place::Object,
        }
    }
}
