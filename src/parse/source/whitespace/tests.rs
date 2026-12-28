//! Whatever the guess is, the token is where a plain loop over the bytes finds it.

use crate::parse::{
    padded::Padded,
    source::{
        Reading,
        Source,
        whitespace::{Indentation, Turn},
    },
};
use alloc::{format, string::String, vec::Vec};
use core::cell::Cell;

/// All turns.
const TURNS: [Turn; 3] = [Turn::In, Turn::Same, Turn::Out];

/// The offset of the first byte of `text` from `start` on that isn't whitespace (RFC 8259 section 2).
fn plain(text: &str, start: usize) -> usize {
    let rest = text.as_bytes().iter().skip(start);
    start + rest.take_while(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r')).count()
}

/// Checks that each way to the token after the whitespace at the start of `text` ends where the plain loop does.
fn check(text: &str, lines: Indentation) {
    let padded = Padded::copy(text).unwrap();
    let reading = Reading::new(padded.lend());
    let source = Source::new(&reading);
    let expected = plain(text, 0);
    for turn in TURNS {
        let lines = Cell::new(lines);
        let token = source.start().token_on_line(turn, &lines);
        assert_eq!(source.offset(token.place()), expected, "{text:?}, {turn:?}, {lines:?}");
        assert_eq!(token.value(), text.as_bytes().get(expected).copied().unwrap_or(0));
    }
    assert_eq!(source.offset(source.start().value_behind_colon().place()), expected, "{text:?}");
    check_behind_comma(text, lines);
}

/// Checks that the token after a comma and `text` is where the plain loop finds it, or that it isn't looked for. That's right
/// if `text` starts with whitespace other than a line break, and if there's no comma.
fn check_behind_comma(text: &str, lines: Indentation) {
    let padded = Padded::copy(&format!(",{text}")).unwrap();
    let reading = Reading::after(padded.lend(), lines);
    let source = Source::new(&reading);
    let token = source.start().token_behind_comma_on_line(source.lines());
    let is_looked_for = text.starts_with(|first: char| first > ' ' || first == '\n');
    let expected = is_looked_for.then(|| (1 + plain(text, 0), text.as_bytes().get(plain(text, 0)).copied().unwrap_or(0)));
    assert_eq!(
        token.map(|token| (source.offset(token.place()), token.value())),
        expected,
        "{text:?}, {lines:?}"
    );
    assert!(source.place(1).token_behind_comma_on_line(source.lines()).is_none());
}

/// Every length around those of a block, with every guess near it.
fn lengths() -> Vec<usize> {
    if cfg!(miri) { [0, 1, 15, 16, 17, 33].into() } else { (0..=50).collect() }
}

#[test]
fn a_line_of_any_length_is_passed_with_any_guess() {
    let line_breaks = ["\n", "\r\n", " \n", "\r", "", "\n\n", "\t\n", " \r\n"];
    for (line_break, fill) in line_breaks.into_iter().flat_map(|line_break| [(line_break, " "), (line_break, "\t")]) {
        for length in lengths() {
            let text = format!("{line_break}{}", fill.repeat(length));
            for depth in (0..5).map(|off| number(length + off).saturating_sub(2)) {
                for guessed in *b" \t" {
                    let lines = Indentation { depth, step: 1, fill: guessed };
                    check(&format!("{text}\"a\""), lines);
                    // The text can end there too.
                    check(&text, lines);
                }
            }
        }
    }
}

#[test]
fn any_other_byte_in_an_indentation_ends_it_or_belongs_to_it() {
    let others = (0..=0x7f_u8).filter(|byte| !cfg!(miri) || matches!(byte, 0 | b'\t' | b'\n' | b'\r' | 0x1f | b' ' | b'!'));
    for other in others.map(char::from) {
        for length in [1, 7, 16, 17, 34] {
            for position in 0..length {
                let text = format!("\n{}{other}{}1", " ".repeat(position), " ".repeat(length - 1 - position));
                check(
                    &text,
                    Indentation {
                        depth: number(length),
                        step: 0,
                        fill: b' ',
                    },
                );
            }
        }
    }
}

/// `length` as an [`Indentation`] has it.
fn number(length: usize) -> u32 {
    u32::try_from(length).unwrap()
}

/// Reads all tokens of `text`, which are single letters, and returns how many lines were not as expected.
fn surprises(text: &str, turn_at: impl Fn(char) -> Turn) -> usize {
    let padded = Padded::copy(text).unwrap();
    let reading = Reading::new(padded.lend());
    let source = Source::new(&reading);
    let lines = source.lines();
    let (mut token, mut count) = (source.start().token_on_line(Turn::Same, lines), 0);
    while token.value() != 0 {
        let turn = turn_at(char::from(token.value()));
        let guess = lines.get().guess(turn);
        token = token.behind().token_on_line(turn, lines);
        count += usize::from(token.value() != 0 && lines.get().depth != guess);
    }
    count
}

#[test]
fn an_indented_text_is_foreseen_after_its_first_lines() {
    for (line_break, fill) in [("\n", "  "), ("\n", "    "), ("\n", "\t"), ("\r\n", "  "), (" \n", "  "), ("\n", "")] {
        let line = |level: usize, token: char| format!("{line_break}{}{token}", fill.repeat(level));
        // A bracket, two lines in it, and out again, many times.
        let text: String = (0..50).flat_map(|_| [line(1, '['), line(2, ','), line(2, 'a'), line(1, ',')]).collect();
        let surprises = surprises(&text, |token| match token {
            '[' => Turn::In,
            'a' => Turn::Out,
            _ => Turn::Same,
        });
        assert!(surprises <= 2, "{surprises} for {line_break:?} and {fill:?}");
    }
}
