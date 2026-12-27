//! Bytes that are UTF-8 and bytes that are not, from two files that test decoders. Each sequence stands in a string and in a
//! key.
//!
//! Unicode 16 section 3.9 says how many bytes that form no character belong together, and each such part becomes one
//! U+FFFD. So the text that comes out when each fault of jstrict is replaced says whether every fault has the right length.

use std::fs;

use jstrict::{ParseErrorKind, Value};

use crate::{files::fetched, verdicts::Verdicts};

/// The sequences of `utf8tests.txt` that are UTF-8, and those that are not.
const SEQUENCES: (usize, usize) = (77, 145);

/// The lines of the file by Markus Kuhn that are UTF-8, and those that are not.
const LINES: (usize, usize) = (232, 68);

/// The bytes as the inside of a JSON string. A byte has an escape only if JSON wants one, so bytes that are not UTF-8 stay.
fn inside_of_a_string(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .flat_map(|&byte| match byte {
            b'"' | b'\\' | ..b' ' => format!("\\u{byte:04x}").into_bytes(),
            other => vec![other],
        })
        .collect()
}

/// The texts that have a string with these bytes as an item and as a key.
fn texts(bytes: &[u8]) -> [Vec<u8>; 2] {
    let string = inside_of_a_string(bytes);
    [("[\"", "\"]"), ("{\"", "\":0}")].map(|(front, behind)| [front.as_bytes(), &string, behind.as_bytes()].concat())
}

/// The text with U+FFFD in the place of each fault, one after the other.
fn with_replacements(mut text: Vec<u8>) -> Vec<u8> {
    while let Err(error) = Value::parse(&text) {
        assert_eq!(error.kind(), ParseErrorKind::InvalidUtf8, "{error} in {}", text.escape_ascii());
        text.splice(error.location().span().range(), "\u{fffd}".bytes());
    }
    text
}

/// Adds the texts of `bytes`, and fails if jstrict finds a character or a fault other than `replaced`, the bytes with U+FFFD
/// in the place of each part that is not UTF-8.
fn check(verdicts: &mut Verdicts, name: &str, bytes: &[u8], replaced: &[u8]) {
    for (text, expected) in texts(bytes).into_iter().zip(texts(replaced)) {
        verdicts.add(name, &text);
        assert_eq!(
            with_replacements(text).escape_ascii().to_string(),
            expected.escape_ascii().to_string(),
            "{name}"
        );
    }
    let [item, _] = texts(replaced);
    let value = Value::parse(&item).unwrap();
    assert_eq!(value.as_array().unwrap()[0].as_str().map(str::as_bytes), Some(replaced), "{name}");
}

/// The bytes of a column with pairs of digits, and whitespace between some of them.
fn bytes(column: &str) -> Vec<u8> {
    let digits: String = column.split_whitespace().collect();
    let (pairs, rest) = digits.as_bytes().as_chunks::<2>();
    assert_eq!(rest, b"", "{column}");
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn a_sequence_is_utf_8_or_has_the_faults_that_the_file_says() {
    let Some(file) = fetched("utf8tests/utf8tests.txt") else { return };
    let mut verdicts = Verdicts::default();
    let file = fs::read_to_string(file).unwrap();
    for line in file.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let columns: Vec<_> = line.split(':').map(str::trim).collect();
        let (sequence, replaced) = match columns.as_slice() {
            [_, "valid", text] => (text.as_bytes().to_vec(), text.as_bytes().to_vec()),
            [_, "valid hex", sequence] => (bytes(sequence), bytes(sequence)),
            [_, "invalid hex", sequence, _without_the_faults, replaced] => (bytes(sequence), bytes(replaced)),
            _ => panic!("no such line: {line}"),
        };
        assert_eq!(sequence == replaced, columns[1].starts_with("valid"), "{line}");
        check(&mut verdicts, line, &sequence, &replaced);
    }
    verdicts.assert_counts(2 * SEQUENCES.0, 2 * SEQUENCES.1);
}

/// The standard library replaces bytes by the same rule of Unicode.
#[test]
fn a_line_of_the_stress_test_is_utf_8_or_has_the_faults_that_the_standard_library_finds() {
    let Some(file) = fetched("nlohmann/markus_kuhn/UTF-8-test.txt") else { return };
    let mut verdicts = Verdicts::default();
    let file = fs::read(file).unwrap();
    for line in file.strip_suffix(b"\n").unwrap().split(|&byte| byte == b'\n') {
        let replaced = String::from_utf8_lossy(line);
        check(&mut verdicts, &replaced, line, replaced.as_bytes());
    }
    verdicts.assert_counts(2 * LINES.0, 2 * LINES.1);
}
