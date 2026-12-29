//! Copies a text and finds out in the same step whether it's ASCII.
//!
//! The parser needs a copy of a text with zero bytes after it, and it needs to know that the text is UTF-8. ASCII is
//! always UTF-8, so for most texts one pass over the bytes answers both.

use crate::scan::{
    level::{Level, Task},
    word::HIGH,
};
use core::mem::MaybeUninit;

/// Copies `from` into the start of `to`, up to the first byte that isn't ASCII or a little less.
///
/// The answer is the number of bytes that are copied, and all of them are ASCII. It's the length of `from` if every byte
/// is ASCII. If `to` is shorter than `from`, the answer is less than that.
pub(crate) struct CopyAscii<'f, 't> {
    /// The bytes to copy.
    pub(crate) from: &'f [u8],
    /// Where they go.
    pub(crate) to: &'t mut [MaybeUninit<u8>],
}

impl Task for CopyAscii<'_, '_> {
    type Answer = usize;

    #[expect(
        clippy::inline_always,
        reason = "a function that takes a level has to be part of the one that is compiled for it"
    )]
    #[inline(always)]
    fn at<L: Level>(self, _: L) -> usize {
        let CopyAscii { from, to } = self;
        let Some(to) = to.get_mut(..from.len()) else { return 0 };
        if from.len() < 64 {
            return copy_short(from, to);
        }
        // A store over the border of two cache lines waits for both of them, and a long copy that starts in the wrong place
        // has one in every other step. So the blocks after the first one start where a line does.
        let line = 64 - to.as_ptr().addr() % 64;
        if let (Some(block), Some(room)) = (from.first_chunk::<64>(), to.first_chunk_mut::<64>())
            && !copy_block(block, room)
        {
            return 0;
        }
        let mut copied = line;
        let blocks = from.get(line..).unwrap_or_default().as_chunks::<64>().0;
        for (block, room) in blocks.iter().zip(to.get_mut(line..).unwrap_or_default().as_chunks_mut::<64>().0) {
            if !copy_block(block, room) {
                return copied;
            }
            copied += block.len();
        }
        match (from.last_chunk::<64>(), to.last_chunk_mut::<64>()) {
            (Some(block), Some(room)) => {
                if copy_block(block, room) {
                    from.len()
                } else {
                    copied
                }
            }
            (None, _) | (_, None) => copied,
        }
    }
}

/// Copies fewer than 64 bytes. Returns their number if all of them are ASCII, and otherwise 0.
#[inline]
fn copy_short(from: &[u8], to: &mut [MaybeUninit<u8>]) -> usize {
    let mut is_ascii = true;
    if let (Some(last), Some(last_room)) = (from.last_chunk::<8>(), to.last_chunk_mut::<8>()) {
        is_ascii = copy_block(last, last_room);
        for (word, room) in from.as_chunks::<8>().0.iter().zip(to.as_chunks_mut::<8>().0) {
            is_ascii &= copy_block(word, room);
        }
    } else {
        for (&byte, room) in from.iter().zip(to) {
            room.write(byte);
            is_ascii &= byte.is_ascii();
        }
    }
    if is_ascii { from.len() } else { 0 }
}

/// Copies a block of whole words. Returns whether all of it is ASCII.
///
/// The compiler turns the words into vectors. The block is looked at before it's written, because a load waits for a store
/// right before it when the two addresses have the same lowest twelve bits. That's how two long texts often lie, each at
/// the start of its own pages.
#[expect(clippy::inline_always, reason = "it has to become part of a function that is compiled for a level")]
#[inline(always)]
fn copy_block<const N: usize>(block: &[u8; N], room: &mut [MaybeUninit<u8>; N]) -> bool {
    let all = block.as_chunks::<8>().0.iter().fold(0, |all, &word| all | u64::from_ne_bytes(word));
    *room = block.map(MaybeUninit::new);
    all & HIGH == 0
}

#[cfg(test)]
mod tests {
    use crate::scan::{
        ascii::CopyAscii,
        at_best_level,
        at_every_level,
        level::{Level, Task},
    };
    use alloc::{vec, vec::Vec};
    use core::mem::{self, MaybeUninit};

    /// Copies a text at a level, and compares what it says about the copy with the text.
    #[derive(Clone, Copy)]
    struct Copies<'t> {
        /// The text.
        from: &'t [u8],
        /// How many bytes after the start of a cache line the copy starts. Miri may put it somewhere else.
        start: usize,
    }

    impl Task for Copies<'_> {
        type Answer = ();

        fn at<L: Level>(self, level: L) {
            let Copies { from, start } = self;
            let mut room = vec![MaybeUninit::new(0xee); 64 + start + from.len() + 3];
            let line = room.as_ptr().align_offset(64).min(64);
            let room = &mut room[line + start..][..from.len() + 3];
            let copied = CopyAscii { from, to: &mut *room }.at(level);
            let first = from.iter().position(|byte| !byte.is_ascii());
            assert!(copied <= first.unwrap_or(from.len()), "{from:x?}");
            assert_eq!(copied == from.len(), first.is_none(), "{from:x?}");
            let copy: Vec<_> = from.iter().copied().take(copied).collect();
            #[expect(unsafe_code, reason = "a test looks at bytes that it has written itself")]
            // SAFETY: the room was filled above.
            let room: Vec<u8> = room.iter().map(|byte| unsafe { byte.assume_init() }).collect();
            assert_eq!(room[..copied], copy, "{from:x?}");
            assert_eq!(room[from.len()..], [0xee; 3], "{from:x?}");
        }
    }

    #[test]
    fn a_copy_ends_before_the_first_byte_that_is_not_ascii() {
        for length in (0..if cfg!(miri) { 20 } else { 200 }).chain(if cfg!(miri) { 126..131 } else { 0..0 }) {
            let mut text: Vec<u8> = (0..length).map(|byte| u8::try_from(byte % 128).unwrap()).collect();
            at_every_level(Copies {
                from: &text,
                start: length % 64,
            });
            for position in (0..length).step_by(if cfg!(miri) { 5 } else { 1 }) {
                for byte in [0x80, 0xff] {
                    let before = mem::replace(&mut text[position], byte);
                    let start = (length + position) % 64;
                    at_every_level(Copies { from: &text, start });
                    text[position] = before;
                }
            }
        }
    }

    #[test]
    fn nothing_is_copied_into_a_room_that_is_too_small() {
        let mut room = [MaybeUninit::new(0); 99];
        assert_eq!(
            at_best_level(CopyAscii {
                from: &[b'a'; 100],
                to: &mut room
            }),
            0
        );
    }
}
