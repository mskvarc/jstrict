//! Every byte behind a start of a text for each state that a parser can be in.

use crate::assert_agreement;

/// Starts of texts, each of which leaves a parser in another state.
pub(crate) const STARTS: [&str; 66] = [
    // In front of a value, and behind the last one.
    "",
    " ",
    "1 ",
    "[]",
    "\"\"",
    "null",
    // In an array.
    "[",
    "[ ",
    "[1,",
    "[1 ",
    "[\"\"",
    "[null",
    "[[]",
    "[{}",
    "[1, ",
    // In an object.
    "{",
    "{ ",
    "{\"a\"",
    "{\"a\" ",
    "{\"a\":",
    "{\"a\": ",
    "{\"a\":1",
    "{\"a\":\"\"",
    "{\"a\":[]",
    "{\"a\":1 ",
    "{\"a\":1,",
    "{\"a\":1, ",
    // In a literal name.
    "t",
    "tr",
    "tru",
    "[true",
    "f",
    "fals",
    "[false",
    "n",
    "nul",
    // In a number.
    "-",
    "0",
    "-0",
    "7",
    "12",
    "0.",
    "0.0",
    "7.5",
    "0e",
    "0E",
    "1e+",
    "1e-",
    "1e5",
    "[-",
    "[0",
    "{\"a\":7.",
    // In a string and in an escape.
    "\"",
    "\"a",
    "[\"\u{e9}",
    "{\"",
    "\"\\",
    "\"\\u",
    "\"\\u0",
    "\"\\u00",
    "\"\\u002",
    "\"\\ud83d",
    "\"\\ud83d\\",
    "\"\\ud83d\\u",
    "\"\\ud83d\\ude0",
    "\"\\udc0",
];

/// What stands behind the byte. Each finishes some of the texts.
const ENDS: [&str; 9] = ["", " ", "]", "}", "\"", "\"]", "1", "0]", ":1}"];

#[test]
fn every_parser_agrees_on_every_byte_in_every_state() {
    for start in STARTS {
        for byte in 0..=u8::MAX {
            for end in ENDS {
                assert_agreement(&[start.as_bytes(), &[byte], end.as_bytes()].concat());
            }
        }
    }
}
