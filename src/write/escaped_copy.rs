//! Copies a text to where it's written, with its escapes.
//!
//! The text is examined in blocks of 16 bytes, and each look finds all the bytes in the block that need an escape. The
//! part between two of them is copied as 16 bytes, however short it is, and whatever is written next overwrites the
//! excess. So no copy depends on a length, and no read has to wait for the position of an escape.
//!
//! As long as the text continues for another 16 bytes, each of these parts is read from the text itself. The last bytes
//! of the text are loaded into registers and shifted there, because no read may go past the end of the text. Copying
//! them to a longer block in memory wouldn't help, because each read would have to wait for the write right before it.
//!
//! The buffer of the writer and the room of the serializer treat what they hold as UTF-8 without checking it again.
//! That relies on [`Copied`] too, which only counts whole characters.
//!
//! It doesn't rely on any kernel of [`scan`](crate::scan). A byte at a position that a kernel reports is written as its
//! escape, or as it is if it doesn't need one, and every other byte is written as it is. [`Stops`] has each position
//! once and in order, so no byte is left out or written twice. A wrong position could therefore produce a text that
//! isn't JSON, but never one that isn't UTF-8.

#[cfg(test)]
mod tests;

use crate::{
    scan::{WIDTH, stops::Stops, stops_in_block, stops_in_blocks},
    write::escape::ESCAPES,
};

/// The most room that a block can take: an escape of six bytes for each of its 16 bytes, and the 16 bytes that are
/// copied after the last one. If the room is this much longer than the text, [`copy_escaped`] gets at least one block
/// further.
pub(crate) const BLOCK: usize = 6 * 16 + 16;

/// The most room that a string of up to 16 bytes can take.
pub(crate) const SHORT_ESCAPED: usize = 1 + BLOCK + 1;

/// How far a text has been copied.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Copied {
    /// How many bytes of the text have been read. They end with a whole character.
    pub(crate) read: usize,
    /// How many bytes were written for them.
    pub(crate) written: usize,
}

/// Writes a string of up to 16 bytes with its quotation marks and escapes, and returns the length of the result. If the
/// string is longer or empty, it returns `None`, and the contents of the room mean nothing.
#[inline]
pub(crate) fn write_short_escaped(room: &mut [u8; SHORT_ESCAPED], text: &[u8]) -> Option<usize> {
    let block = Block::of(text, 0).filter(|block| block.length == text.len())?;
    let end = 1 + block.write(room, 1)?;
    *room.first_mut()? = b'"';
    *room.get_mut(end)? = b'"';
    Some(end + 1)
}

/// Writes `text` with its escapes and its quotation marks to `room`, which has at least one byte. The first `copied`
/// bytes of the text are already there, after the position of the opening mark, and none of them needs an escape.
///
/// Returns the length of the string. If the room might not hold all of it, the `Err` says how much of the text is
/// there. In that case the opening mark counts as written, and the closing one is missing.
#[inline]
pub(crate) fn write_escaped(room: &mut [u8], text: &str, copied: usize) -> Result<usize, Copied> {
    let Some((open, room)) = room.split_first_mut() else {
        return Err(Copied { read: 0, written: 0 });
    };
    *open = b'"';
    let Copied { read, written } = copy_escaped(room, text, copied);
    match room.get_mut(written) {
        Some(close) if read == text.len() => {
            *close = b'"';
            Ok(written + 2)
        }
        Some(_) | None => Err(Copied { read, written: written + 1 }),
    }
}

/// Copies `text` with its escapes to `room`, as far as the room is sure to hold it. The first `copied` bytes are
/// already there, and none of them needs an escape.
#[inline]
pub(crate) fn copy_escaped(room: &mut [u8], text: &str, copied: usize) -> Copied {
    let bytes = text.as_bytes();
    let mut done = Copied { read: copied, written: copied };
    while done.read < bytes.len() {
        match copy_blocks(room, bytes, done).or_else(|| copy_block(room, bytes, done)) {
            Some(behind) => done = behind,
            None => return whole_characters(text, done),
        }
    }
    done
}

/// Copies four blocks that are followed by at least 16 more bytes of the text. Returns `None` if there aren't that
/// many, or if the room might not hold the blocks. The contents of the room after `done` then mean nothing.
#[inline]
fn copy_blocks(room: &mut [u8], text: &[u8], done: Copied) -> Option<Copied> {
    let window = text.get(done.read..)?.first_chunk::<80>()?;
    let blocks = window.as_chunks().0.first_chunk()?;
    let mut written = done.written;
    if let Some(stops) = stops_in_blocks(blocks) {
        for (start, (block, stops)) in (0..).step_by(16).zip(blocks.iter().zip(stops)) {
            written += write_parts(room, written, *block, 16, stops, |stop| {
                let [byte, behind @ ..] = window.get(start + stop..)?.first_chunk::<17>()?;
                Some((*byte, *behind))
            })?;
        }
    } else {
        *room.get_mut(written..)?.as_chunks_mut().0.first_chunk_mut()? = *blocks;
        written += 64;
    }
    Some(Copied { read: done.read + 64, written })
}

/// Copies one block, or the rest of the text if that's shorter. Returns `None` if there's nothing left, or if the room
/// might not hold it. The contents of the room after `done` then mean nothing.
#[inline]
fn copy_block(room: &mut [u8], text: &[u8], done: Copied) -> Option<Copied> {
    let block = Block::of(text, done.read)?;
    let read = done.read + block.length;
    let written = done.written + block.write(room, done.written)?;
    Some(Copied { read, written })
}

/// Moves `done` back to the end of the last whole character. The bytes that this takes away are as many in the room as
/// in the text, because [`ESCAPES`] keeps every byte that isn't ASCII as it is.
#[cold]
fn whole_characters(text: &str, done: Copied) -> Copied {
    let back = (0..done.read).take_while(|back| !text.is_char_boundary(done.read - back)).count();
    Copied {
        read: done.read - back,
        written: done.written - back,
    }
}

/// Up to 16 bytes of a text in registers.
struct Block {
    /// The bytes. The first one is the lowest, and everything above the last one is zero.
    bytes: u128,
    /// The number of bytes.
    length: usize,
    /// The positions of the bytes that need an escape.
    stops: Stops<WIDTH>,
}

impl Block {
    /// Loads the bytes of `text` from `start` on, or returns `None` if there are none.
    #[inline]
    fn of(text: &[u8], start: usize) -> Option<Block> {
        let rest = text.get(start..).filter(|rest| !rest.is_empty())?;
        let length = rest.len().min(16);
        let (bytes, stops) = if let Some(block) = rest.first_chunk() {
            (u128::from_le_bytes(*block), stops_in_block(block))
        } else if let Some(last) = text.last_chunk() {
            // This block ends where the text does, so its first bytes are from before `start`.
            let before = 16 - length;
            (u128::from_le_bytes(*last) >> (8 * before), stops_in_block(last).behind(before))
        } else {
            let bytes = of_a_short_text(rest)?;
            (bytes, stops_in_block(&bytes.to_le_bytes()).within(length))
        };
        Some(Block { bytes, length, stops })
    }

    /// Writes the bytes with their escapes to `room` from `start` on, and returns the length of the result, or `None`
    /// if the room might not hold it.
    #[inline]
    fn write(self, room: &mut [u8], start: usize) -> Option<usize> {
        let Block { bytes, length, stops } = self;
        write_parts(room, start, bytes.to_le_bytes(), length, stops, |stop| {
            let rest = bytes >> (8 * stop);
            let [byte, ..] = rest.to_le_bytes();
            Some((byte, (rest >> 8).to_le_bytes()))
        })
    }
}

/// Returns a text of one to 15 bytes as a number, with the first byte lowest, or `None` if it's empty.
///
/// The text is read from both ends. The two reads may overlap, because a byte that's in both of them is the same in
/// both.
#[inline]
fn of_a_short_text(text: &[u8]) -> Option<u128> {
    let length = text.len();
    if let Some((first, last)) = text.first_chunk().zip(text.last_chunk()) {
        let (first, last) = (u64::from_le_bytes(*first), u64::from_le_bytes(*last));
        return Some(u128::from(first) | u128::from(last) << (8 * (length - 8)));
    }
    if let Some((first, last)) = text.first_chunk().zip(text.last_chunk()) {
        let (first, last) = (u32::from_le_bytes(*first), u32::from_le_bytes(*last));
        return Some(u128::from(u64::from(first) | u64::from(last) << (8 * (length - 4))));
    }
    let (first, middle, last) = (*text.first()?, *text.get(length / 2)?, *text.last()?);
    let number = u64::from(first) | u64::from(middle) << (8 * (length / 2)) | u64::from(last) << (8 * (length - 1));
    Some(u128::from(number))
}

/// Writes a block of `length` bytes to `room` from `start` on, and replaces the byte at each of the `stops` with what
/// [`ESCAPES`] has for it. `first` holds the start of the block. `at` returns the byte at a stop and the 16 bytes after
/// it, of which the ones past the end of the block mean nothing.
///
/// Returns the length of what it wrote, or `None` if the room has less than [`BLOCK`] bytes.
#[inline]
fn write_parts(
    room: &mut [u8],
    start: usize,
    first: [u8; 16],
    length: usize,
    stops: Stops<WIDTH>,
    at: impl Fn(usize) -> Option<(u8, [u8; 16])>,
) -> Option<usize> {
    let room: &mut [u8; BLOCK] = room.get_mut(start..)?.first_chunk_mut()?;
    let (mut end, mut from, mut part) = (0, 0, first);
    for stop in stops {
        *room.get_mut(end..)?.first_chunk_mut()? = part;
        end += stop - from;
        let (byte, behind) = at(stop)?;
        let escape = ESCAPES.get(usize::from(byte))?;
        *room.get_mut(end..)?.first_chunk_mut()? = escape.bytes();
        end += escape.length();
        (from, part) = (stop + 1, behind);
    }
    *room.get_mut(end..)?.first_chunk_mut()? = part;
    Some(end + length - from)
}
