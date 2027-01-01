//! Copies a text and finds out in the same step whether it's UTF-8.
//!
//! The parser needs a copy of a text with zero bytes after it, and it needs to know that the text is UTF-8 (RFC 8259
//! section 8.1). ASCII is always UTF-8, so for most texts one pass over the bytes answers both.
//!
//! The copy goes in blocks of 64 bytes. A block with a byte that isn't ASCII starts a run, which ends where the next block
//! without one starts. A character of several bytes has no ASCII byte (RFC 3629 section 3), so none reaches out of its
//! run, and the text is UTF-8 exactly when each run is. Only the runs go through the check of `simdutf8`, and in a text
//! with a few characters of other scripts they are a small part of it. A run of [`LONG_RUN`] bytes ends that, and
//! everything from its start to the end of the text is checked in one piece.

use crate::scan::{
    level::{Level, Task},
    word::HIGH,
};
use core::mem::MaybeUninit;
use simdutf8::basic;

/// How many bytes a run goes on behind its first block before the rest of the text is copied and checked in one piece,
/// if more blocks follow. Such a text is not ASCII in most places, so a look at each of its blocks is wasted.
const LONG_RUN: usize = 4096;

/// Copies `from` into the start of `to`, and says whether `from` is UTF-8.
///
/// If the answer is `true`, all of `from` is copied. It's `false` too if `to` is shorter than `from`.
///
/// The memory safety of the parser depends on this being right, because it takes the copy for a `str` without another
/// check.
pub(crate) struct CopyUtf8<'f, 't> {
    /// The bytes to copy.
    pub(crate) from: &'f [u8],
    /// Where they go.
    pub(crate) to: &'t mut [MaybeUninit<u8>],
}

impl Task for CopyUtf8<'_, '_> {
    type Answer = bool;

    #[expect(
        clippy::inline_always,
        reason = "a function that takes a level has to be part of the one that is compiled for it"
    )]
    #[inline(always)]
    fn at<L: Level>(self, _: L) -> bool {
        let CopyUtf8 { from, to } = self;
        let Some(to) = to.get_mut(..from.len()) else { return false };
        let (Some(first), Some(first_room)) = (from.first_chunk::<64>(), to.first_chunk_mut::<64>()) else {
            return copy_short(from, to) || is_utf8(from, 0, from.len());
        };
        // The start of the run that the last block belongs to, which hasn't been checked.
        let mut run = if copy_block(first, first_room) { None } else { Some(0) };
        // A store over the border of two cache lines waits for both of them, and a long copy that starts in the wrong place
        // has one in every other step. So the blocks after the first one start where a line does. They overlap the first
        // block and the last one, which changes nothing for a run: the bytes that two blocks share are ASCII if one of the
        // two is.
        let line = 64 - to.as_ptr().addr() % 64;
        let blocks = from.get(line..).unwrap_or_default().as_chunks::<64>().0;
        let rooms = to.get_mut(line..).unwrap_or_default().as_chunks_mut::<64>().0;
        let mut pairs = blocks.iter().zip(rooms);
        let mut copied = line;
        loop {
            match run {
                None => {
                    let Some(plain) = pairs.by_ref().position(|(block, room)| !copy_block(block, room)) else {
                        break;
                    };
                    run = Some(copied + 64 * plain);
                    copied += 64 * (plain + 1);
                }
                Some(start) => {
                    let left = pairs.len();
                    match pairs.by_ref().take(LONG_RUN / 64).position(|(block, room)| copy_block(block, room)) {
                        Some(others) => {
                            let end = copied + 64 * others;
                            copied = end + 64;
                            if !is_utf8(from, start, end) {
                                return false;
                            }
                            run = None;
                        }
                        None if pairs.len() == 0 => break,
                        None => {
                            let rest = copied + 64 * (left - pairs.len());
                            return copy_rest(from, to, rest) && is_utf8(from, start, from.len());
                        }
                    }
                }
            }
        }
        let Some(last_is_ascii) = copy_last(from, to) else { return false };
        // The last block starts inside the blocks before it. So it starts after every byte of a run that isn't ASCII if
        // it's ASCII itself, and at the start of a character if they are.
        let last = from.len() - 64;
        match (run, last_is_ascii) {
            (None, true) => true,
            (None, false) => is_utf8(from, last, from.len()),
            (Some(start), true) => is_utf8(from, start, last),
            (Some(start), false) => is_utf8(from, start, from.len()),
        }
    }
}

/// Copies the last 64 bytes of `from` to the same place in `to`, which is as long. Returns whether they are ASCII, or
/// `None` if there are fewer.
#[expect(clippy::inline_always, reason = "it has to become part of a function that is compiled for a level")]
#[inline(always)]
fn copy_last(from: &[u8], to: &mut [MaybeUninit<u8>]) -> Option<bool> {
    Some(copy_block(from.last_chunk::<64>()?, to.last_chunk_mut::<64>()?))
}

/// Copies the bytes of `from` from `start` on to the same place in `to`, which is as long. Returns whether there was
/// such a place.
#[cold]
#[inline(never)]
fn copy_rest(from: &[u8], to: &mut [MaybeUninit<u8>], start: usize) -> bool {
    let (Some(rest), Some(room)) = (from.get(start..), to.get_mut(start..)) else {
        return false;
    };
    for (byte, room) in rest.iter().zip(room) {
        room.write(*byte);
    }
    true
}

/// Whether the bytes of `from` between two offsets are UTF-8. No bytes at all are UTF-8, and offsets that aren't in
/// `from` give `false`.
///
/// It's a call, so that the loop of the copy stays as small as it is for a text in ASCII.
#[inline(never)]
fn is_utf8(from: &[u8], start: usize, end: usize) -> bool {
    from.get(start..end).is_some_and(|run| basic::from_utf8(run).is_ok())
}

/// Copies fewer than 64 bytes into a room that is as long. Returns whether all of them are ASCII.
#[inline]
fn copy_short(from: &[u8], to: &mut [MaybeUninit<u8>]) -> bool {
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
    is_ascii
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
        at_best_level,
        at_every_level,
        level::{Level, Task},
        utf8::{CopyUtf8, LONG_RUN},
    };
    use alloc::{vec, vec::Vec};
    use core::{mem::MaybeUninit, str};

    /// Copies a text at a level, and compares the answer and the copy with the text.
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
            let is_utf8 = CopyUtf8 { from, to: &mut *room }.at(level);
            assert_eq!(is_utf8, str::from_utf8(from).is_ok(), "{from:x?}");
            #[expect(unsafe_code, reason = "a test looks at bytes that it has written itself")]
            // SAFETY: the room was filled above.
            let room: Vec<u8> = room.iter().map(|byte| unsafe { byte.assume_init() }).collect();
            if is_utf8 {
                assert_eq!(room[..from.len()], *from, "{from:x?}");
            }
            assert_eq!(room[from.len()..], [0xee; 3], "{from:x?}");
        }
    }

    /// Characters of two, three and four bytes, and what isn't one: a byte that continues nothing, a byte that no
    /// character has, the start of a character without its end, a form that is too long, and a surrogate (RFC 3629
    /// sections 3 and 4).
    const PIECES: [&[u8]; 9] = [
        "\u{e9}".as_bytes(),
        "\u{20ac}".as_bytes(),
        "\u{1f600}".as_bytes(),
        &[0x80],
        &[0xff],
        &[0xe2, 0x82],
        &[0xf0, 0x9f, 0x98],
        &[0xc0, 0x80],
        &[0xed, 0xa0, 0x80],
    ];

    #[test]
    fn a_text_is_copied_and_known_to_be_utf8_wherever_its_other_bytes_are() {
        for length in (0..if cfg!(miri) { 20 } else { 200 }).chain(if cfg!(miri) { 126..131 } else { 0..0 }) {
            let mut text: Vec<u8> = (0..length).map(|byte| u8::try_from(byte % 128).unwrap()).collect();
            at_every_level(Copies {
                from: &text,
                start: length % 64,
            });
            for position in (0..length).step_by(if cfg!(miri) { 5 } else { 1 }) {
                for piece in PIECES {
                    let Some(place) = text.get_mut(position..position + piece.len()) else {
                        continue;
                    };
                    let before = place.to_vec();
                    place.copy_from_slice(piece);
                    let start = (length + position) % 64;
                    at_every_level(Copies { from: &text, start });
                    text[position..position + piece.len()].copy_from_slice(&before);
                }
            }
        }
    }

    #[test]
    fn a_long_run_and_what_comes_after_it_are_checked_too() {
        // Miri only has the time for one, which is long enough for the rest to be copied in one piece. In its AVX2 code,
        // `simdutf8` makes a pointer past the end of a text of this length for a prefetch, and Miri stops there, so
        // that build gets a run that is checked before it is long.
        let runs: &[usize] = if cfg!(all(miri, target_feature = "avx2")) {
            &[LONG_RUN - 128]
        } else if cfg!(miri) {
            &[LONG_RUN + 64]
        } else {
            &[LONG_RUN - 128, LONG_RUN, LONG_RUN + 64, 3 * LONG_RUN]
        };
        for &run in runs {
            let mut text = "\u{e9}".repeat(run / 2).into_bytes();
            text.extend_from_slice(&[b'a'; 300]);
            text.extend_from_slice("\u{20ac}".as_bytes());
            text.extend_from_slice(&[b'b'; 300]);
            at_every_level(Copies { from: &text, start: 0 });
            for position in [0, 1, 63, 64, run / 2, run - 1, run, run + 299, run + 300, run + 301, text.len() - 1] {
                for byte in [0x80, 0xff, b'c'] {
                    let mut text = text.clone();
                    text[position] = byte;
                    at_every_level(Copies {
                        from: &text,
                        start: position % 64,
                    });
                }
            }
        }
    }

    /// The rest of the text starts right behind the blocks of the run, however many blocks follow them.
    #[test]
    fn what_follows_a_long_run_is_copied_at_every_length() {
        // Miri has the time for two lengths, and its AVX2 build can't have a long run at all, for the reason above.
        let lengths = if cfg!(all(miri, target_feature = "avx2")) {
            0..0
        } else if cfg!(miri) {
            LONG_RUN + 128..LONG_RUN + 132
        } else {
            LONG_RUN..LONG_RUN + 320
        };
        for length in lengths.step_by(2) {
            let text = "\u{e9}".repeat(length / 2).into_bytes();
            for start in [0, 1, 63] {
                at_every_level(Copies { from: &text, start });
            }
        }
    }

    /// Such a byte has the highest bit and no other one, so a block of them is the mask for that bit itself.
    #[test]
    fn a_text_of_bytes_that_continue_nothing_is_not_utf8() {
        // In its AVX2 code, `simdutf8` makes a pointer for a prefetch past the end of a run of two blocks that ends where
        // the text does, and Miri stops there, so that build gets the shorter texts alone.
        let two_blocks: &[usize] = if cfg!(all(miri, target_feature = "avx2")) { &[] } else { &[128, 200] };
        for &length in [8, 16, 63, 64, 65].iter().chain(two_blocks) {
            at_every_level(Copies {
                from: &vec![0x80; length],
                start: length % 64,
            });
        }
    }

    /// The second run starts where the first one has left the count of the copied bytes.
    #[test]
    fn a_second_run_is_checked_wherever_the_copy_starts() {
        for start in 0..if cfg!(miri) { 8 } else { 64 } {
            for gap in [64, 127, 200] {
                for piece in PIECES {
                    let mut text = "\u{e9}".as_bytes().to_vec();
                    text.extend_from_slice(&vec![b'a'; gap]);
                    text.extend_from_slice(piece);
                    text.extend_from_slice(&[b'b'; 200]);
                    at_every_level(Copies { from: &text, start });
                }
            }
        }
    }

    #[test]
    fn runs_with_ascii_between_them_are_checked_one_by_one() {
        let mut text = Vec::new();
        for _ in 0..if cfg!(miri) { 4 } else { 40 } {
            text.extend_from_slice(&[b'a'; 448]);
            text.extend_from_slice("\u{e9}".repeat(32).as_bytes());
        }
        at_every_level(Copies { from: &text, start: 7 });
        for position in [448, 511, 512, 961, text.len() / 2, text.len() - 512, text.len() - 64, text.len() - 1] {
            for byte in [0x80, 0xff, b'c'] {
                let mut text = text.clone();
                text[position] = byte;
                at_every_level(Copies {
                    from: &text,
                    start: position % 64,
                });
            }
        }
    }

    #[test]
    fn nothing_is_said_about_a_text_whose_room_is_too_small() {
        let mut room = [MaybeUninit::new(0); 99];
        assert!(!at_best_level(CopyUtf8 {
            from: &[b'a'; 100],
            to: &mut room
        }));
    }
}
