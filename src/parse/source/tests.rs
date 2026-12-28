//! The scans from every place of a text, which under Miri also shows that no read leaves the buffer.

use crate::{
    number::grammar::Cursor,
    parse::{
        expected::Expected,
        fault::{Fault, FaultKind},
        padded::Padded,
        source::{Byte, Reading, Source},
    },
    scan::{
        at_every_level,
        baseline,
        level::{Level, Task},
    },
};
use alloc::{format, string::String};

/// The offset and the value of a byte.
fn described<'a>(source: Source<'a>, byte: Byte<'a>) -> (usize, u8) {
    (source.offset(byte.place()), byte.value())
}

/// The first place of `text` from `start` on whose byte is one that `stops` wants, or the end of the text.
fn expected(text: &str, start: usize, stops: fn(u8) -> bool) -> (usize, u8) {
    let found = text.bytes().enumerate().skip(start).find(|&(_, byte)| stops(byte));
    found.unwrap_or((text.len(), 0))
}

/// Every scan from every place of `text` stops where a look at one byte after the other does.
fn check(text: &str) {
    at_every_level(Scans(text));
}

/// Does every scan of a level from every place of a text.
#[derive(Clone, Copy)]
struct Scans<'t>(&'t str);

impl Task for Scans<'_> {
    type Answer = ();

    fn at<L: Level>(self, level: L) {
        let Scans(text) = self;
        let padded = Padded::copy(text).unwrap();
        let reading = Reading::new(padded.lend());
        let source = Source::new(&reading);
        for start in 0..=text.len() {
            let place = source.place(start);
            assert_eq!(source.offset(place), start);
            assert_eq!(source.is_end(place), start == text.len());
            let string = expected(text, start, |byte| byte < b' ' || byte == b'"' || byte == b'\\');
            assert_eq!(described(source, place.string_end(level).byte()), string, "{text:?} from {start}");
            assert_eq!(described(source, place.key_end(level).byte()), string, "{text:?} from {start}");
            let token = expected(text, start, |byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
            assert_eq!(described(source, place.token(level)), token, "{text:?} from {start}");
            let digits = expected(text, start, |byte| !byte.is_ascii_digit());
            assert_eq!(described(source, Byte::at(place).skip_digits()), digits, "{text:?} from {start}");
        }
    }
}

#[test]
fn a_scan_stops_at_the_first_byte_that_ends_it() {
    let texts = [
        String::new(),
        "a".repeat(70),
        "7".repeat(70),
        " ".repeat(70),
        "\t\r\n ".repeat(5),
        format!("{spaces}[\r\n{spaces}\t{spaces}1\n\t", spaces = " ".repeat(17)),
        "0123456789abcdef".repeat(2) + "\"" + &"1".repeat(20) + "\\n",
        "\u{e9}\u{1f600}".repeat(6) + "\u{1f}" + " 12",
        "1\0 \0\"\0a\0".repeat(4),
        " 8/:9".repeat(8),
    ];
    for text in texts {
        check(&text);
    }
}

#[test]
fn no_step_goes_behind_the_end() {
    let padded = Padded::copy("[ ").unwrap();
    let reading = Reading::new(padded.lend());
    let source = Source::new(&reading);
    let bracket = source.start().token(baseline());
    assert_eq!(described(source, bracket), (0, b'['));
    let end = bracket.behind().token(baseline());
    assert_eq!(described(source, end), (2, 0));
    assert_eq!(described(source, end.behind().token(baseline())), (2, 0));
    assert_eq!(described(source, end.step()), (2, 0));
    assert_eq!(source.offset(source.place(3)), 2);
}

#[test]
fn the_end_of_a_text_differs_from_a_zero_byte_in_it() {
    let padded = Padded::copy("\0").unwrap();
    let reading = Reading::new(padded.lend());
    let source = Source::new(&reading);
    let unexpected = |offset| source.unexpected(Expected::End, source.place(offset));
    assert_eq!(unexpected(0), Fault::new(FaultKind::Character(Expected::End), 0));
    assert_eq!(unexpected(1), Fault::new(FaultKind::End(Expected::End), 1));
    assert!(!source.is_end(source.start()));
}
