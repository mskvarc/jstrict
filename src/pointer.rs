//! Writes and reads the steps of a JSON Pointer (RFC 6901).
//!
//! A pointer is a series of steps, and the empty one refers to the whole value.

use alloc::{borrow::Cow, string::String};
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

/// Returns the steps of `pointer` without their escapes, or `None` if the text isn't a JSON Pointer (section 3).
///
/// A pointer is empty or starts with a slash, and each `~` in it is part of the escape `~0` or `~1`.
pub(crate) fn steps(pointer: &str) -> Option<impl Iterator<Item = Cow<'_, str>>> {
    let starts_well = pointer.is_empty() || pointer.starts_with('/');
    let has_only_escapes = pointer.split('~').skip(1).all(|behind| behind.starts_with(['0', '1']));
    // What's in front of the first slash is empty, and it isn't a step.
    (starts_well && has_only_escapes).then(|| pointer.split('/').skip(1).map(decoded))
}

/// Decodes the escapes of a step. `~1` goes first, so that `~01` becomes `~1` and not a slash (section 4).
fn decoded(step: &str) -> Cow<'_, str> {
    if step.contains('~') {
        Cow::Owned(step.replace("~1", "/").replace("~0", "~"))
    } else {
        Cow::Borrowed(step)
    }
}

/// Returns the index of an item that `step` names, or `None` if it isn't one. An index has no sign and no zero in front
/// of other digits, and `-` stands for the item after the last one, which doesn't exist (section 4).
pub(crate) fn index(step: &str) -> Option<usize> {
    let is_index = step == "0" || (!step.starts_with('0') && step.bytes().all(|byte| byte.is_ascii_digit()));
    step.parse().ok().filter(|_| is_index)
}

#[cfg(test)]
mod tests {
    use crate::pointer::{index, push_index, push_key, steps};
    use alloc::{borrow::Cow, string::String, vec, vec::Vec};

    /// The steps of a text that is a pointer.
    fn read(pointer: &str) -> Option<Vec<Cow<'_, str>>> {
        steps(pointer).map(Iterator::collect)
    }

    #[test]
    fn the_steps_come_without_their_escapes() {
        assert_eq!(read(""), Some(vec![]));
        assert_eq!(read("/"), Some(vec!["".into()]));
        assert_eq!(read("//a/"), Some(vec!["".into(), "a".into(), "".into()]));
        assert_eq!(read("/a~1b/m~0n/~01/~10"), Some(vec!["a/b".into(), "m~n".into(), "~1".into(), "/0".into()]));
    }

    #[test]
    fn a_text_without_a_slash_in_front_or_with_a_lone_tilde_is_no_pointer() {
        for text in ["a", "~0", " /a", "#/a", "/~", "/a~", "/~2", "/~/0", "/~0~"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn only_digits_without_a_zero_in_front_are_an_index() {
        assert_eq!(
            ["0", "7", "10", "4294967296"].map(index),
            [Some(0), Some(7), Some(10), usize::try_from(4_294_967_296_u64).ok()]
        );
        for step in ["", "-", "-1", "+1", "00", "01", "1.0", "1e1", " 1", "\u{661}", "99999999999999999999999999"] {
            assert_eq!(index(step), None, "{step}");
        }
    }

    #[test]
    fn what_is_written_is_read_again() {
        let mut path = String::new();
        for key in ["a/b", "~1", "", "m~n/"] {
            push_key(&mut path, key);
        }
        push_index(&mut path, 12);
        assert_eq!(read(&path), Some(vec!["a/b".into(), "~1".into(), "".into(), "m~n/".into(), "12".into()]));
    }
}
