//! `==` and `Hash` of a number, both based on its exact value.

use crate::number::{
    Number,
    NumberBuf,
    normal::{Normal, is_same_value},
};
use core::hash::{Hash, Hasher};

/// Two numbers are equal if their exact values are, however they're spelled.
impl PartialEq for Number {
    fn eq(&self, other: &Number) -> bool {
        is_same_value(self, other)
    }
}

impl Eq for Number {}

/// Equal numbers have equal hashes.
impl Hash for Number {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Normal::of(self).hash(state);
    }
}

impl PartialEq for NumberBuf {
    fn eq(&self, other: &NumberBuf) -> bool {
        **self == **other
    }
}

impl PartialEq<Number> for NumberBuf {
    fn eq(&self, other: &Number) -> bool {
        **self == *other
    }
}

impl PartialEq<NumberBuf> for Number {
    fn eq(&self, other: &NumberBuf) -> bool {
        *self == **other
    }
}

impl PartialEq<&Number> for NumberBuf {
    fn eq(&self, other: &&Number) -> bool {
        **self == **other
    }
}

impl PartialEq<NumberBuf> for &Number {
    fn eq(&self, other: &NumberBuf) -> bool {
        **self == **other
    }
}

impl Eq for NumberBuf {}

impl Hash for NumberBuf {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}
