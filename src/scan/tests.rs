//! The kernel of the build and the portable one against a reference that looks at one byte after the other.

use crate::scan::{
    at_every_level,
    digits,
    level::{Level, Task},
    portable::{stop_in_block as stop_in_two_words, stops_in_block as stops_in_two_words, stops_in_blocks as stops_in_eight_words},
    stop,
    stop_in_block,
    stops::Stops,
    stops_in_block,
    stops_in_blocks,
};
use alloc::vec::Vec;
use jstrict_oracles::pairs::Random;

/// The bytes on both sides of each border between those that a scan stops at and the others, and some that are one of these
/// but for the highest bit.
const BORDERS: [u8; 18] = [
    0x00, 0x1f, 0x20, 0x21, b'"', 0x23, 0x5b, b'\\', 0x5d, 0x7f, 0x80, 0xa2, 0xdc, 0xff, b'/', b'0', b'9', b':',
];

/// The bytes that RFC 8259 section 7 wants to be escaped, and the quotation mark that ends a string.
fn stops_a_string(byte: u8) -> bool {
    byte == b'"' || byte == b'\\' || byte < 0x20
}

/// All positions in `block` of a byte that has to be escaped.
fn stops_of(block: &[u8]) -> Vec<usize> {
    (0..block.len()).filter(|&position| stops_a_string(block[position])).collect()
}

/// Finds the first stop in 64 bytes, and in each half and quarter of them, at the level that it runs at.
#[derive(Clone, Copy)]
struct FirstStop([u8; 64]);

impl Task for FirstStop {
    type Answer = ();

    fn at<L: Level>(self, level: L) {
        let FirstStop(block) = self;
        assert_eq!(level.stop_in_64(&block), stops_of(&block).first().copied(), "{block:x?}");
        for half in block.as_chunks::<32>().0 {
            assert_eq!(level.stop_in_32(half), stops_of(half).first().copied(), "{half:x?}");
        }
        for quarter in block.as_chunks::<16>().0 {
            assert_eq!(level.stop_in_16(quarter), stops_of(quarter).first().copied(), "{quarter:x?}");
        }
    }
}

/// Every kernel finds in `block` what the reference finds.
fn check(block: [u8; 16]) {
    let expected = stops_of(&block);
    assert_eq!(stop_in_two_words(&block), expected.first().copied(), "{block:x?}");
    assert_eq!(stop_in_block(&block), expected.first().copied(), "{block:x?}");
    assert_eq!(stops_in_two_words(&block).collect::<Vec<_>>(), expected, "{block:x?}");
    assert_eq!(stops_in_block(&block).collect::<Vec<_>>(), expected, "{block:x?}");
    let (words, _) = block.as_chunks::<8>();
    for &word in words {
        assert_eq!(stop(word), word.iter().position(|&byte| stops_a_string(byte)), "{word:x?}");
        let expected = word.iter().position(|byte| !byte.is_ascii_digit()).unwrap_or(8);
        assert_eq!(digits(word), expected, "{word:x?}");
    }
}

#[test]
fn every_byte_is_judged_right_at_every_position() {
    // One after the other would take Miri minutes.
    let others: &[u8] = if cfg!(miri) { b"7" } else { b"a7\xff" };
    for &other in others {
        for byte in 0..=0xff {
            for position in 0..16 {
                let mut block = [other; 16];
                block[position] = byte;
                check(block);
            }
        }
    }
}

#[test]
fn every_level_judges_every_byte_right_at_every_position() {
    let others: &[u8] = if cfg!(miri) { b"7" } else { b"a7\xff" };
    for &other in others {
        for byte in 0..=0xff {
            for position in 0..64 {
                let mut block = [other; 64];
                block[position] = byte;
                at_every_level(FirstStop(block));
                // A stop after it isn't the first one.
                block[63] = b'"';
                at_every_level(FirstStop(block));
            }
        }
    }
}

/// A subtraction in a word borrows from the next byte, so the byte behind a stop is where a mistake would be.
#[test]
fn the_first_of_two_stops_counts() {
    for first in BORDERS {
        for second in BORDERS {
            for position in 0..15 {
                let mut block = [b'5'; 16];
                block[position] = first;
                block[position + 1] = second;
                check(block);
            }
        }
    }
}

#[test]
fn the_stops_of_a_part_of_a_block_are_counted_from_its_beginning() {
    let mut random = Random::new(3);
    for _ in 0..if cfg!(miri) { 5 } else { 1_000 } {
        let block = [(); 16].map(|()| b"a\"\n\xff"[random.below(4)]);
        for length in 1..=16 {
            let (front, back) = (stops_of(&block[..length]), stops_of(&block[16 - length..]));
            assert_eq!(stops_in_block(&block).within(length).collect::<Vec<_>>(), front, "{block:x?}, {length}");
            assert_eq!(stops_in_block(&block).behind(16 - length).collect::<Vec<_>>(), back, "{block:x?}, {length}");
            assert_eq!(stops_in_two_words(&block).within(length).collect::<Vec<_>>(), front, "{block:x?}, {length}");
            assert_eq!(stops_in_two_words(&block).behind(16 - length).collect::<Vec<_>>(), back, "{block:x?}, {length}");
        }
    }
}

/// Every kernel finds in four blocks at once what the reference finds in each of them, and nothing if there is nothing.
fn check_four(blocks: [[u8; 16]; 4]) {
    let expected = blocks.each_ref().map(|block| stops_of(block));
    let expected = expected.iter().any(|stops| !stops.is_empty()).then_some(expected);
    assert_eq!(stops_in_eight_words(&blocks).map(|stops| stops.map(Iterator::collect)), expected, "{blocks:x?}");
    assert_eq!(stops_in_blocks(&blocks).map(|stops| stops.map(Iterator::collect)), expected, "{blocks:x?}");
}

#[test]
fn every_byte_is_judged_right_at_every_position_of_four_blocks() {
    let every: Vec<u8> = (0..=0xff).collect();
    // All of them would take Miri minutes.
    let (others, bytes): (&[u8], &[u8]) = if cfg!(miri) { (b"!", &BORDERS) } else { (b"!a\xff", &every) };
    for &other in others {
        for &byte in bytes {
            for position in 0..64 {
                let mut blocks = [[other; 16]; 4];
                blocks.as_flattened_mut()[position] = byte;
                check_four(blocks);
            }
        }
    }
}

/// Four blocks with none or a few stops, because with many of them no answer depends on a single byte.
#[test]
fn four_blocks_are_judged_like_each_of_them() {
    let mut random = Random::new(4);
    for _ in 0..if cfg!(miri) { 100 } else { 100_000 } {
        let mut blocks = [[(); 16]; 4].map(|block| block.map(|()| u8::try_from(random.below(0x100)).unwrap() | 0x80));
        for _ in 0..random.below(4) {
            blocks[random.below(4)][random.below(16)] = u8::try_from(random.below(0x100)).unwrap();
        }
        check_four(blocks);
    }
}

/// A position comes once and none is behind the block, also if a kernel gives several bits for a byte or bits above the
/// last.
#[test]
fn every_mark_is_a_position_of_the_block_and_comes_once() {
    fn positions<const WIDTH: usize>(marks: u64) {
        let expected: Vec<_> = (0..16).filter(|position| marks >> (position * WIDTH) & 1 == 1).collect();
        assert_eq!(Stops::<WIDTH>::new(marks).collect::<Vec<_>>(), expected, "{marks:x}");
    }
    let mut random = Random::new(5);
    for _ in 0..if cfg!(miri) { 20 } else { 10_000 } {
        let marks = u64::from_le_bytes([(); 8].map(|()| u8::try_from(random.below(0x100)).unwrap()));
        positions::<1>(marks);
        positions::<4>(marks);
    }
}

#[test]
fn random_blocks_are_judged_right() {
    let blocks = if cfg!(miri) { 500 } else { 1_000_000 };
    let mut random = Random::new(1);
    for _ in 0..blocks {
        let block = [(); 16].map(|()| u8::try_from(random.below(0x100)).unwrap());
        check(block);
        // Few random bytes are digits or stops, so these are the same bytes brought closer to them.
        check(block.map(|byte| byte & 0x3f));
        check(block.map(|byte| b'0' + byte % 11));
    }
}
