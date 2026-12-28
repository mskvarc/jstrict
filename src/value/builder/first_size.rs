//! Guesses from the start of a text how much memory its value needs.
//!
//! Nobody knows that before the text has been read. A guess that is too low costs one more allocation, and one that is too
//! high keeps memory that nothing uses for as long as the value lives. A look at the whole text would take longer than either
//! is worth.

use crate::value::{Member, Str, Value};

/// The part of a text that shows whether it's indented and whether it has containers inside. A shorter text isn't looked at.
const GLANCE: usize = 64;

/// The part of a text in which bytes are counted.
const SAMPLE: usize = 512;

/// How many bytes the values of most texts need at most for each byte of the text that isn't whitespace.
const USUAL: usize = 4;

/// Guesses how many bytes the first piece of the block for the value of `text` should have.
///
/// A compact text is taken for one without whitespace.
#[inline]
pub(super) fn first_size(text: &[u8]) -> usize {
    let Some(glance) = text.first_chunk::<GLANCE>() else {
        return text.len().saturating_mul(USUAL);
    };
    let is_nested = count(glance, is_opening) > 1;
    let is_indented = count(glance, |byte| byte == b'\n') > 0;
    if is_nested && !is_indented {
        text.len().saturating_mul(USUAL)
    } else {
        size_by_sample(text)
    }
}

/// Guesses how many bytes the first piece should have for a text that is indented or may be a list without others in it.
///
/// Such a list can need far more than other values. It is written to the block at once and is copied if it has to move, so it
/// gets room for all of its parts and for their texts, and a quarter on top.
#[inline(never)]
fn size_by_sample(text: &[u8]) -> usize {
    let sample = text.get(..SAMPLE).unwrap_or(text);
    let of_all = |count: usize| count.saturating_mul(text.len()) / sample.len().max(1);
    let dense = of_all(count(sample, |byte| byte > b' '));
    if count(sample, is_opening) > 1 {
        return dense.saturating_mul(USUAL);
    }
    let parts = of_all(count(sample, |byte| byte == b',')) + 1;
    let part = if sample.contains(&b'{') { size_of::<Member>() } else { size_of::<Value>() };
    // A text that is too long for its place in the list goes to the block. Of short parts with different lengths some do.
    let texts = if dense / parts > size_of::<Str>() { dense } else { dense / 2 };
    parts.saturating_mul(part).saturating_add(texts).saturating_mul(5) / 4
}

/// Whether a byte opens an array or an object. The two brackets differ in one bit.
#[inline]
fn is_opening(byte: u8) -> bool {
    byte | 0x20 == b'{'
}

/// Counts the bytes for which `is_counted` is true.
#[inline]
fn count(bytes: &[u8], is_counted: impl Fn(u8) -> bool) -> usize {
    // A length that is known and a sum of single bytes let the compiler take a whole vector at a time.
    let of = |bytes: &[u8]| usize::from(bytes.iter().map(|byte| u8::from(is_counted(*byte))).sum::<u8>());
    let (chunks, rest) = bytes.as_chunks::<64>();
    let (words, rest) = rest.as_chunks::<8>();
    chunks.iter().map(|chunk| of(chunk)).sum::<usize>() + words.iter().map(|word| of(word)).sum::<usize>() + of(rest)
}

#[cfg(test)]
mod tests {
    use super::{count, first_size};
    use crate::value::{Member, Value};
    use alloc::{format, string::String, vec::Vec};

    #[test]
    fn bytes_are_counted_at_every_length() {
        let bytes = Vec::from_iter((0..200_u8).map(|number| number % 3));
        for length in 0..=bytes.len() {
            let bytes = &bytes[..length];
            assert_eq!(count(bytes, |byte| byte == 1), (length + 1) / 3, "{length} bytes");
        }
    }

    /// Then the list never has to move.
    #[test]
    fn a_list_without_others_in_it_gets_room_for_all_of_its_parts() {
        for count in [40, 100, 400] {
            let items = format!("[{}]", Vec::from_iter((0..count).map(|_| "7")).join(","));
            let members = format!("{{{}}}", Vec::from_iter((0..count).map(|_| r#""a":7"#)).join(","));
            for (text, part) in [(items, size_of::<Value>()), (members, size_of::<Member>())] {
                let (guess, needed) = (first_size(text.as_bytes()), count * part);
                assert!((needed..2 * needed).contains(&guess), "{guess} for {needed} in {text:.8}");
            }
        }
    }

    #[test]
    fn whitespace_asks_for_no_memory() {
        let compact = format!("[{}]", Vec::from_iter((0..60).map(|_| r#"{"name":[true]}"#)).join(","));
        let indented = compact.replace('{', &format!("\n{}{{", String::from_iter([' '; 60])));
        let (compact, indented) = (first_size(compact.as_bytes()), first_size(indented.as_bytes()));
        assert!(indented.abs_diff(compact) < compact / 4, "{indented} and {compact}");
    }
}
