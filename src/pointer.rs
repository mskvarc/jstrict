//! Writes the steps of a JSON Pointer (RFC 6901).
//!
//! A pointer is a series of steps, and the empty one refers to the whole value.

use alloc::string::String;
use itoa::Buffer;

/// Adds the step to item `index` of an array, counted from 0.
pub(crate) fn push_index(path: &mut String, index: usize) {
    path.push('/');
    path.push_str(Buffer::new().format(index));
}

/// Adds the step to the member with the key `key` of an object, escaped as in section 3.
pub(crate) fn push_key(path: &mut String, key: &str) {
    path.push('/');
    for character in key.chars() {
        match character {
            '~' => path.push_str("~0"),
            '/' => path.push_str("~1"),
            other => path.push(other),
        }
    }
}
