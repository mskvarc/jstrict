//! Runs of one byte with something else at every place in them. Parsers read such runs in blocks, so the place decides which
//! of their ways a byte takes.

use jstrict_oracles::{reference, subject::SUBJECT};

use crate::assert_agreement;

/// The length of the longest runs, which is a little more than two blocks of 64 bytes.
const LONGEST: usize = 132;

/// What stands before a run, the byte of the run, and what stands behind it.
const RUNS: [(&str, u8, &str); 8] = [
    ("\"", b'a', "\""),
    ("{\"", b'~', "\":0}"),
    ("[\"\u{e9}\",\"", b'\x7f', "\"]"),
    ("[", b' ', "0]"),
    ("[0", b'\n', ",1]"),
    ("", b'7', ""),
    ("[-0.", b'0', "e1]"),
    ("[1e+", b'9', "]"),
];

/// What stands at one place of a run in place of a byte, or of as many as it has.
const PIECES: [&[u8]; 14] = [
    b"\"",
    b"\\",
    b"\\n",
    b"\\u00e9",
    b"\n",
    b"\t",
    b"\x1f",
    b"\x00",
    b" ",
    b"0",
    b".",
    b"\xc3\xa9",
    b"\xf0\x9f\x98\x80",
    b"\x80",
];

/// Calls `check` with every run of up to [`LONGEST`] bytes, on its own and with each piece at each place.
fn for_every_run(lengths: &[usize], mut check: impl FnMut(&[u8])) {
    for (before, byte, behind) in RUNS {
        for &length in lengths {
            let run = [before.as_bytes(), &vec![byte; length], behind.as_bytes()].concat();
            check(&run);
            for place in before.len()..before.len() + length {
                for piece in PIECES {
                    let rest = run.get(place + piece.len()..).unwrap_or_default();
                    check(&[&run[..place], piece, rest].concat());
                }
            }
        }
    }
}

/// The lengths around the ends of the blocks, for the parsers that are slow to compare.
#[test]
fn every_parser_agrees_on_what_stands_in_a_run() {
    for_every_run(&[1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65], assert_agreement);
}

#[test]
fn jstrict_finds_what_stands_at_any_place_of_a_run_of_any_length() {
    let step = if cfg!(debug_assertions) { 5 } else { 1 };
    let lengths: Vec<_> = (0..=LONGEST).step_by(step).collect();
    for_every_run(&lengths, |text| {
        let expected = reference::read(text);
        assert_eq!(SUBJECT.parser.unexplained(text, &expected), [], "{:?}", text.escape_ascii().to_string());
    });
}
