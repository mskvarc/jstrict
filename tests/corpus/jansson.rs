//! The suite of jansson, a parser in C. Its directories say what a parser has to do, its files `output` have the text that
//! jansson writes, and its files `error` say up to where it had read when it refused a text.

use std::collections::BTreeMap;

use jstrict::{ParseErrorKind, ParseOptions};
use jstrict_oracles::subject::SUBJECT;

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

/// The files of each case, by the name of the case and that of the file.
type Cases = BTreeMap<String, BTreeMap<String, Vec<u8>>>;

/// The directories, with the number of texts that RFC 8259 accepts and refuses in each.
const DIRECTORIES: [(&str, usize, usize); 4] = [
    ("valid", 35, 0),
    ("encoding-flags", 12, 0),
    ("invalid", ACCEPTED_NOW.len(), 45),
    ("invalid-unicode", 0, 18),
];

/// The texts of `invalid` that RFC 8259 accepts against the name of the directory, and why.
const ACCEPTED_NOW: [(&str, &str); 7] = [
    ("null", "section 2 allows any value outside of an array or object"),
    ("null-byte-in-object-key", "section 7 allows the escape of U+0000"),
    ("null-escape-in-string", "section 7 allows the escape of U+0000"),
    ("real-negative-overflow", "section 6 has no limit for a number"),
    ("real-positive-overflow", "section 6 has no limit for a number"),
    ("too-big-negative-integer", "section 6 has no limit for an integer"),
    ("too-big-positive-integer", "section 6 has no limit for an integer"),
];

/// The case whose output has four digits of each number, because its environment asks for that.
const ROUNDED: &str = "real-precision";

/// The levels that jansson allows.
const LEVELS: usize = 2048;

/// How many faults are where jansson had read up to, and how many are in front of that, in the last token that it read.
const FAULTS: (usize, usize) = (75, 47);

/// The cases of a directory of the suite, or `None` without the corpus.
fn cases(directory: &str) -> Option<Cases> {
    let mut cases = Cases::new();
    for file in below(&fetched("jansson/test/suites")?.join(directory)).unwrap() {
        // The scripts that run the suite stand beside the cases.
        if let Some((case, name)) = file.name.split_once('/') {
            cases.entry(case.to_owned()).or_default().insert(name.to_owned(), file.text);
        }
    }
    Some(cases)
}

#[test]
fn a_text_is_accepted_or_refused_as_its_directory_says() {
    for (directory, accepted, refused) in DIRECTORIES {
        let Some(cases) = cases(directory) else { return };
        let mut verdicts = Verdicts::default();
        for (case, files) in &cases {
            verdicts.add(case, &files["input"]);
        }
        verdicts.assert_counts(accepted, refused);
        if directory == "invalid" {
            assert_eq!(verdicts.accepted, ACCEPTED_NOW.map(|(case, _)| case));
        }
    }
}

/// jansson keeps a double of each number with a fraction or an exponent, and so does the canonical form.
#[test]
fn a_text_has_the_value_that_jansson_writes() {
    for directory in ["valid", "encoding-flags"] {
        let Some(cases) = cases(directory) else { return };
        for (case, files) in cases.iter().filter(|(case, _)| *case != ROUNDED) {
            let [input, output] = ["input", "output"].map(|name| (SUBJECT.canonical)(&files[name]));
            assert!(input.is_some() && input == output, "{case}: {input:?} and {output:?}");
        }
    }
}

/// jansson counts the characters of a line and the bytes of the text up to the place where it stopped, which is behind the
/// token that it could not use. It names that token.
struct Stop<'a> {
    /// The line, from 1.
    line: usize,
    /// The characters of the line in front of the place.
    characters: usize,
    /// The bytes of the text in front of the place.
    offset: usize,
    /// What is wrong.
    message: &'a str,
}

impl<'a> Stop<'a> {
    /// The place and the message in a file.
    fn read(file: &'a [u8]) -> Stop<'a> {
        let (place, message) = str::from_utf8(file).unwrap().trim_end().split_once('\n').unwrap();
        let numbers: Vec<usize> = place.split(' ').map(|number| number.parse().unwrap()).collect();
        let [line, characters, offset] = numbers.try_into().unwrap();
        Stop {
            line,
            characters,
            offset,
            message,
        }
    }

    /// Whether `start`, a place in front of this one in `text`, is in what the message names.
    fn names(&self, text: &[u8], start: usize) -> bool {
        // It reads a string to its end before it looks at the escapes, and then names the escape.
        if let Some(escape) = self.message.strip_prefix("invalid Unicode '") {
            return text[start..].starts_with(escape.trim_end_matches('\'').as_bytes());
        }
        let token = match self.message.split_once(" near ").unwrap().1 {
            // A zero byte is the end of the text to it.
            "end of file" => "\0",
            token => token.strip_prefix('\'').and_then(|token| token.strip_suffix('\'')).unwrap(),
        };
        text[..self.offset].ends_with(token.as_bytes()) && self.offset - token.len() <= start
    }
}

#[test]
fn a_fault_is_where_jansson_stopped_or_in_the_last_token_that_it_read() {
    let (mut exact, mut in_a_token) = (0, 0);
    for directory in ["invalid", "invalid-unicode"] {
        let Some(cases) = cases(directory) else { return };
        for (case, files) in cases.iter().filter(|(case, _)| ACCEPTED_NOW.iter().all(|(accepted, _)| accepted != case)) {
            let text = files["input"].as_slice();
            // The suite reads most texts a second time without the whitespace around them, and some have another error then.
            let variants = [
                ("error.normal", Some(text)),
                ("error.strip", (!files.contains_key("nostrip")).then_some(text.trim_ascii())),
            ];
            for (name, text) in variants {
                let Some(text) = text else { continue };
                let stop = Stop::read(files.get("error").unwrap_or_else(|| &files[name]));
                let error = ParseOptions::new().max_depth(LEVELS).parse_value(text).unwrap_err();
                let place = error.location();
                let start = place.span().start();
                if start == stop.offset {
                    exact += 1;
                    assert_eq!((place.line(), place.column()), (stop.line, stop.characters + 1), "{case}: {error}");
                } else {
                    in_a_token += 1;
                    assert_ne!(error.kind(), ParseErrorKind::InvalidUtf8, "{case}: {error}");
                    assert_eq!(place.line(), stop.line, "{case}: {error}");
                    assert!(start < stop.offset && stop.names(text, start), "{case}: {error}, and jansson: {}", stop.message);
                }
            }
        }
    }
    assert_eq!((exact, in_a_token), FAULTS);
}
