//! Copies a text to where it's written, and finds out on the way whether it needs an escape.
//!
//! Most strings in JSON are short, too short for a call of `memcpy` to pay off. So a few bytes are copied as a block
//! from the start and a block from the end, and the two can overlap.
//!
//! There's a function for each of three lengths, because most strings in a text are about equally long, which makes the
//! branch to the right function predictable. A caller that writes many strings chooses between them itself, so that a
//! short copy doesn't also need a call that the compiler didn't inline.
//!
//! The buffer of the writer and the room of the serializer treat what they hold as UTF-8 without checking it again.
//! That relies on the answers of these functions too: when one of them says that it has copied a text, all the bytes
//! are there.

use crate::scan::{stop_in_block, stops_in_blocks};

/// The longest string that [`write_short`] writes. Most strings and nearly all keys fit.
pub(crate) const SHORT: usize = 16;

/// The longest string that [`copy_medium`] copies. Nearly all strings that aren't short fit.
pub(crate) const MEDIUM: usize = 64;

/// Copies `text` to `room`, which has the same length.
#[inline]
pub(crate) fn copy(room: &mut [u8], text: &[u8]) {
    match text.len() {
        0 => {}
        1..=3 => drop(copy_letters(room, text)),
        4..=8 => drop(copy_ends::<4>(room, text)),
        9..=16 => drop(copy_ends::<8>(room, text)),
        17..=32 => drop(copy_ends::<16>(room, text)),
        _ => room.copy_from_slice(text),
    }
}

/// Writes a string of up to [`SHORT`] bytes with its quotation marks. Returns `false` if the string is longer or needs
/// an escape, and the contents of the room then mean nothing.
#[inline]
pub(crate) fn write_short(room: &mut [u8; SHORT + 2], text: &[u8]) -> bool {
    let Some(close) = room.get_mut(text.len() + 1) else { return false };
    *close = b'"';
    let [open, room @ ..] = room;
    *open = b'"';
    copy_short(room, text).is_some_and(is_plain)
}

/// Copies up to [`SHORT`] bytes, and returns all of them in two words. They can be in any order, and some can be there
/// twice. The rest of the words is filled with spaces.
#[inline]
fn copy_short(room: &mut [u8], text: &[u8]) -> Option<[u64; 2]> {
    const SPACES: u64 = u64::from_le_bytes([b' '; 8]);
    let room = room.get_mut(..text.len())?;
    if let Some((first, last)) = copy_ends::<8>(room, text) {
        return Some([u64::from_le_bytes(first), u64::from_le_bytes(last)]);
    }
    if let Some((first, last)) = copy_ends::<4>(room, text) {
        let (first, last) = (u32::from_le_bytes(first), u32::from_le_bytes(last));
        return Some([u64::from(first) | u64::from(last) << 32, SPACES]);
    }
    match copy_letters(room, text) {
        Some([first, middle, last]) => Some([u64::from_le_bytes([first, middle, last, b' ', b' ', b' ', b' ', b' ']), SPACES]),
        None => Some([SPACES; 2]),
    }
}

/// Whether none of the bytes in the two words needs an escape.
#[inline]
fn is_plain([low, high]: [u64; 2]) -> bool {
    let block = u128::from(low) | u128::from(high) << 64;
    stop_in_block(&block.to_le_bytes()).is_none()
}

/// Writes `text` with its quotation marks to `room`, which is two bytes longer, if none of its bytes needs an escape.
/// `copy` is [`copy_medium`] or [`copy_long`], or another function with the same result.
///
/// If a byte needs an escape, the `Err` is the number of bytes that are sure to be in the room, after the position of
/// the opening mark. The mark itself isn't there in that case. If the room is too short even for the two marks, the
/// number is 0.
#[inline]
pub(crate) fn write_plain(room: &mut [u8], text: &[u8], copy: impl FnOnce(&mut [u8], &[u8]) -> Result<(), usize>) -> Result<(), usize> {
    let [open, room @ .., close] = room else { return Err(0) };
    copy(room, text)?;
    *open = b'"';
    *close = b'"';
    Ok(())
}

/// Copies `text`, which has more than [`SHORT`] and at most [`MEDIUM`] bytes, to `room`, which has the same length. All
/// lengths up to 31 take the same steps, and so do all the longer ones.
///
/// If a byte needs an escape, the `Err` is the number of bytes before it that are sure to be in the room, as for
/// [`copy_long`]. Here that's always 0.
#[inline]
pub(crate) fn copy_medium(room: &mut [u8], text: &[u8]) -> Result<(), usize> {
    let copied = if text.len() < 32 {
        copy_two_blocks(room, text)
    } else {
        copy_four_blocks(room, text)
    };
    copied.ok_or(0)
}

/// Copies `text`, which has more than [`MEDIUM`] bytes, to `room`, which has the same length. It copies 64 bytes at a
/// time.
///
/// If a byte needs an escape, the `Err` is the number of bytes before it that are sure to be in the room.
#[inline]
pub(crate) fn copy_long(room: &mut [u8], text: &[u8]) -> Result<(), usize> {
    let (mut rest, mut copied) = (text, 0);
    while let Some((blocks, behind)) = rest.split_first_chunk::<64>()
        && let Some(room) = room.get_mut(copied..).and_then(|room| room.as_chunks_mut().0.first_chunk_mut())
    {
        let Some(blocks) = blocks.as_chunks().0.first_chunk().filter(|blocks| stops_in_blocks(blocks).is_none()) else {
            return Err(copied);
        };
        *room = *blocks;
        copied += 64;
        rest = behind;
    }
    if rest.len() > SHORT {
        return copy_medium(room.get_mut(copied..).unwrap_or_default(), rest).map_err(|_| copied);
    }
    // At most 16 bytes are left, so the last block of the text covers all of them. Most of the time it starts in the
    // part that's already copied.
    let last = text.last_chunk::<16>().filter(|last| stop_in_block(last).is_none());
    match (room.last_chunk_mut(), last) {
        (Some(room), Some(last)) => {
            *room = *last;
            Ok(())
        }
        _ => Err(copied),
    }
}

/// Does the same as [`copy_medium`] and [`copy_long`], for a `text` of any length.
#[cfg(any(test, feature = "serde"))]
#[inline]
pub(crate) fn copy_plain(room: &mut [u8], text: &[u8]) -> Result<(), usize> {
    if text.len() > MEDIUM {
        copy_long(room, text)
    } else if text.len() > SHORT {
        copy_medium(room, text)
    } else if copy_short(room, text).is_some_and(is_plain) {
        Ok(())
    } else {
        Err(0)
    }
}

/// Copies 16 to 32 bytes. Returns `None` if one of them needs an escape.
#[inline]
fn copy_two_blocks(room: &mut [u8], text: &[u8]) -> Option<()> {
    let (first, last) = copy_ends::<16>(room, text)?;
    (stop_in_block(&first).is_none() && stop_in_block(&last).is_none()).then_some(())
}

/// Copies 32 to 64 bytes. Returns `None` if one of them needs an escape.
#[inline]
fn copy_four_blocks(room: &mut [u8], text: &[u8]) -> Option<()> {
    let (first, last) = copy_ends::<32>(room, text)?;
    let blocks = [*first.first_chunk()?, *first.last_chunk()?, *last.first_chunk()?, *last.last_chunk()?];
    stops_in_blocks(&blocks).is_none().then_some(())
}

/// Copies one to three bytes: the first, the middle and the last one, which can be the same byte.
#[inline]
fn copy_letters(room: &mut [u8], text: &[u8]) -> Option<[u8; 3]> {
    let (first, middle, last) = (*text.first()?, *text.get(text.len() / 2)?, *text.last()?);
    *room.get_mut(text.len() / 2)? = middle;
    *room.first_mut()? = first;
    *room.last_mut()? = last;
    Some([first, middle, last])
}

/// Copies `N` to `2 * N` bytes: the first `N` and the last `N`, which can overlap. This avoids a call of `memcpy`.
#[inline]
fn copy_ends<const N: usize>(room: &mut [u8], text: &[u8]) -> Option<([u8; N], [u8; N])> {
    let (first, last) = (*text.first_chunk()?, *text.last_chunk()?);
    *room.first_chunk_mut()? = first;
    *room.last_chunk_mut()? = last;
    Some((first, last))
}

#[cfg(test)]
mod tests {
    use crate::write::text_copy::{MEDIUM, SHORT, copy, copy_long, copy_medium, copy_plain, write_short};
    use alloc::{format, string::String, vec};

    /// A copy that returns how much it has copied if a byte needs an escape.
    type Copy = fn(&mut [u8], &[u8]) -> Result<(), usize>;

    /// Returns the function for the length of a text, and the one for any length.
    fn copies(length: usize) -> [Copy; 2] {
        let of_the_length = if length > MEDIUM {
            copy_long
        } else if length > SHORT {
            copy_medium
        } else {
            copy_plain
        };
        [of_the_length, copy_plain]
    }

    #[test]
    fn a_text_of_any_length_is_copied_and_nothing_behind_it() {
        for length in 0..=200 {
            let text: String = ('0'..='Z').filter(char::is_ascii_alphanumeric).cycle().take(length).collect();
            let mut room = vec![b'?'; length + 1];
            copy(&mut room[..length], text.as_bytes());
            assert_eq!(room, format!("{text}?").as_bytes());
            for copy in copies(length) {
                room.fill(b'?');
                assert_eq!(copy(&mut room[..length], text.as_bytes()), Ok(()));
                assert_eq!(room, format!("{text}?").as_bytes());
            }
        }
    }

    #[test]
    fn a_byte_that_needs_an_escape_is_seen_at_any_position_and_all_in_front_is_copied() {
        for length in (1..=2 * MEDIUM + 2).chain([190, 191, 192, 193]).step_by(if cfg!(miri) { 11 } else { 1 }) {
            for position in (0..length).step_by(if cfg!(miri) { 7 } else { 1 }) {
                for byte in [b'"', b'\\', 0, b'\n', 0x1f] {
                    let mut text = vec![b'a'; length];
                    text[position] = byte;
                    for copy in copies(length) {
                        let mut room = vec![b'?'; length];
                        let copied = copy(&mut room, &text).unwrap_err();
                        assert!(
                            copied <= position && position - copied < 64,
                            "{byte} at {position} of {length}, {copied} copied"
                        );
                        assert_eq!(room[..copied], text[..copied]);
                    }
                    assert!(!write_short(&mut [0; SHORT + 2], &text), "{byte} at {position} of {length}");
                }
            }
        }
    }
}
