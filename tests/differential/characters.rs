//! Every character as itself and as an escape, read and written. What each stands for is known without a parser.

use jstrict::{Document, ParseErrorKind, Value};

use crate::assert_agreement;

/// How many characters go into one string.
const PIECE: usize = 4_096;

/// Every character of Unicode, in strings of [`PIECE`] of them.
fn every_character() -> Vec<String> {
    let all: Vec<char> = ('\0'..=char::MAX).collect();
    assert_eq!(all.len(), 0x11_0000 - 0x800);
    all.chunks(PIECE).map(|piece| piece.iter().collect()).collect()
}

/// `text` as a string of JSON, by the words of RFC 8259 section 7: a quotation mark, a reverse solidus and the characters up
/// to U+001F have an escape, a short one where there is one.
fn quoted(text: &str) -> String {
    let escaped = |character: char| match character {
        '"' => "\\\"".to_owned(),
        '\\' => "\\\\".to_owned(),
        '\u{8}' => "\\b".to_owned(),
        '\u{c}' => "\\f".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        '\0'..='\u{1f}' => format!("\\u{:04x}", u32::from(character)),
        other => other.to_string(),
    };
    format!("\"{}\"", text.chars().map(escaped).collect::<String>())
}

#[test]
fn every_character_is_read_and_written_in_a_string_and_in_a_key() {
    for text in every_character() {
        let string = quoted(&text);
        assert_eq!(serde_json::to_string(&text).unwrap(), string);
        let json = format!("{{{string}:{string}}}");
        let (value, document) = (Value::parse(&json).unwrap(), Document::parse(&json).unwrap());
        assert_eq!((value.to_string(), document.to_string()), (json.clone(), json));
        for root in [(&value).into(), document.root()] {
            let member = root.as_object().unwrap().members().next().unwrap();
            assert_eq!((member.key(), member.value().as_str()), (&*text, Some(&*text)));
        }
        assert_eq!(Value::from(&*text).to_string(), string);
    }
}

/// RFC 8259 section 7: the four digits can be of either case.
#[test]
fn every_escape_of_four_digits_is_the_character_with_that_number() {
    for unit in 0..=u16::MAX {
        let upper = format!("\"\\u{unit:04X}\"");
        for text in [format!("\"\\u{unit:04x}\""), upper] {
            if let Some(character) = char::from_u32(unit.into()) {
                let value = Value::parse(&text).unwrap();
                assert!(value.as_str().unwrap().chars().eq([character]), "{text}");
            } else {
                let error = Value::parse(&text).unwrap_err();
                assert_eq!((error.kind(), error.location().span().range()), (ParseErrorKind::LoneSurrogate, 1..7), "{text}");
            }
        }
    }
}

/// RFC 8259 section 7 writes a character past U+FFFF as the two halves of its surrogate pair.
#[test]
fn every_surrogate_pair_is_the_character_that_it_stands_for() {
    let mut characters = '\u{10000}'..=char::MAX;
    for high in 0xd800..0xdc00 {
        let pairs: Vec<_> = (0xdc00..0xe000).map(|low| format!("\\u{high:x}\\u{low:X}")).collect();
        let value = Value::parse(format!("\"{}\"", pairs.concat())).unwrap();
        assert!(value.as_str().unwrap().chars().eq(characters.by_ref().take(pairs.len())), "{high:x}");
    }
    assert_eq!(characters.next(), None);
}

/// The first and the last unit of each half, and those beside them.
#[test]
fn every_parser_agrees_on_halves_of_pairs_beside_each_other() {
    let units = [0x0000, 0x0022, 0xd7ff, 0xd800, 0xd801, 0xdbff, 0xdc00, 0xdc01, 0xdfff, 0xe000, 0xffff];
    for (first, second) in units.iter().flat_map(|first| units.iter().map(move |second| (first, second))) {
        for between in ["", "a", "\\n", "\\\\", " ", "\\u0061"] {
            for behind in ["", "\\u", "\\udc0", "\\ude00"] {
                assert_agreement(format!("{{\"\\u{first:04x}{between}\\u{second:04X}{behind}\":0}}").as_bytes());
            }
        }
    }
}

#[test]
fn every_parser_agrees_on_every_byte_at_every_digit_of_an_escape() {
    for place in 0..4 {
        for byte in 0..=u8::MAX {
            for start in ["\"\\u", "\"\\ud83d\\u"] {
                let mut digits = *b"dE00";
                digits[place] = byte;
                assert_agreement(&[start.as_bytes(), &digits, b"\""].concat());
            }
        }
    }
}

#[test]
fn every_parser_agrees_on_every_byte_behind_a_reverse_solidus() {
    for byte in 0..=u8::MAX {
        for text in [
            &[b'"', b'\\', byte, b'"'][..],
            &[b'"', b'\\', byte],
            &[b'"', b'a', b'\\', b'\\', b'\\', byte, b'"', b'"'],
        ] {
            assert_agreement(text);
        }
    }
}
