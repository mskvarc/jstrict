//! Finds the end of a string in a text that's known to be JSON.
//!
//! Nothing here checks the text. A text that isn't JSON gives an offset that means nothing, and never one past its end.
//!
//! The bytes after the last whole block of 64 are copied to a block of their own with zeros after them, so nothing is
//! read past the end of the text. [`children`](crate::scan::children) finds the end of an array or an object.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::scan::{
    at_best_level,
    baseline,
    level::{Level, Task},
    strings::StringScan,
};

/// Returns the offset behind the string at the start of `text`, whose first byte is its opening quotation mark.
#[inline]
pub(crate) fn end_of_string(text: &[u8]) -> usize {
    // Most strings end in here, and then it takes less time than choosing a level.
    if let Some(start) = text.get(1..).and_then(|inside| inside.first_chunk())
        && let Some(stop) = baseline().stop_in_16(start)
        && start.get(stop) == Some(&b'"')
    {
        return stop + 2;
    }
    at_best_level(EndOfString(text))
}

/// Finds the end of the string at the start of a text.
struct EndOfString<'t>(&'t [u8]);

impl Task for EndOfString<'_> {
    type Answer = usize;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> usize {
        let EndOfString(text) = self;
        let (mut at, mut room) = (1, [0; 64]);
        while at < text.len() {
            match level.stop_in_64(block(text, at, &mut room)) {
                None => at += 64,
                Some(stop) => {
                    at += stop;
                    match text.get(at) {
                        Some(b'"') => return at + 1,
                        // The byte after a backslash belongs to the escape, and it can be a quotation mark. Any other byte
                        // that stops the scan isn't JSON.
                        Some(_) => at += 2,
                        None => return text.len(),
                    }
                }
            }
        }
        text.len()
    }
}

/// Returns the 64 bytes from `at` on. If there are fewer, it's `room` with the bytes that are left and zeros after them.
#[inline(always)]
pub(super) fn block<'b>(text: &'b [u8], at: usize, room: &'b mut [u8; 64]) -> &'b [u8; 64] {
    let rest = text.get(at..).unwrap_or_default();
    if let Some(block) = rest.first_chunk() {
        return block;
    }
    *room = [0; 64];
    let is_copied = copy_ends::<32>(room, rest) || copy_ends::<16>(room, rest) || copy_ends::<8>(room, rest);
    if !is_copied {
        for (byte, &left) in room.iter_mut().zip(rest) {
            *byte = left;
        }
    }
    room
}

/// Copies `N` to `2 * N` bytes to the start of `room`: the first `N` and the last `N`, which can overlap. Returns
/// `false` if there are fewer.
#[inline(always)]
fn copy_ends<const N: usize>(room: &mut [u8; 64], bytes: &[u8]) -> bool {
    let (Some(first), Some(last)) = (bytes.first_chunk::<N>(), bytes.last_chunk::<N>()) else {
        return false;
    };
    if let Some(start) = room.first_chunk_mut() {
        *start = *first;
    }
    if let Some(end) = room.get_mut(bytes.len() - N..).and_then(<[u8]>::first_chunk_mut) {
        *end = *last;
    }
    true
}

#[cfg(test)]
mod tests {
    use crate::scan::{
        at_every_level,
        level::{Level, Task},
        skip::{EndOfString, end_of_string},
    };
    use alloc::{format, vec::Vec};
    use jstrict_oracles::pairs::Random;

    /// Finds the end of a string one byte after the other.
    fn slow_end_of_string(text: &[u8]) -> usize {
        let mut at = 1;
        while let Some(&byte) = text.get(at) {
            at += match byte {
                b'"' => return at + 1,
                b'\\' => 2,
                _ => 1,
            };
        }
        text.len()
    }

    /// Compares the kernels of a level with the slow functions.
    #[derive(Clone, Copy)]
    struct Same<'t>(&'t [u8]);

    impl Task for Same<'_> {
        type Answer = ();

        fn at<L: Level>(self, level: L) {
            let Same(text) = self;
            assert_eq!(EndOfString(text).at(level), slow_end_of_string(text), "{text:x?}");
        }
    }

    /// Strings full of escapes, so that these meet at the borders of the blocks. Some are cut off.
    #[test]
    fn every_level_finds_the_same_end_in_random_strings() {
        /// What the strings are made of.
        const INSIDE: [&[&[u8]]; 3] = [&[b"a", b"]", b"\\\"", b"\\\\"], &[b"\\\\"], &[b"a"]];
        let mut random = Random::new(5);
        for _ in 0..if cfg!(miri) { 30 } else { 50_000 } {
            let (mut text, inside) = (Vec::from(*b"\""), INSIDE[random.below(3)]);
            (0..random.below(150)).for_each(|_| text.extend_from_slice(inside[random.below(inside.len())]));
            text.extend_from_slice(b"\",\"b\"");
            // A cut can be behind a backslash.
            text.truncate(1 + random.below(text.len()));
            at_every_level(Same(&text));
        }
    }

    /// Every length up to a few blocks, so that the end is at each position of a block, with an escape at each place.
    #[test]
    fn a_string_ends_behind_its_quotation_mark() {
        for length in 0..200 {
            let plain = format!("\"{}\"", "a".repeat(length));
            let behind = format!("{plain},\"b\"]");
            assert_eq!(end_of_string(behind.as_bytes()), plain.len(), "{length}");
            for escape in [r#"\""#, r"\\", r"\n", r"\\\\", r#"\\\""#] {
                for before in [0, length / 2, length] {
                    let string = format!("\"{}{escape}{}\"", "a".repeat(before), "\u{e9}".repeat(length - before));
                    let behind = format!("{string}\"]");
                    assert_eq!(end_of_string(behind.as_bytes()), string.len(), "{string}");
                }
            }
        }
    }

    #[test]
    fn a_text_that_is_no_json_ends_at_its_end() {
        for text in ["\"", "\"\\", "\"\\\"", "\"abc"] {
            assert_eq!(end_of_string(text.as_bytes()), text.len().max(1), "{text}");
        }
    }
}
