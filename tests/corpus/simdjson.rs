//! The files of simdjson and simdjson-data. Many are built to break a parser that reads blocks of bytes.

use crate::{
    files::{below, fetched, json_below},
    verdicts::Verdicts,
};

/// The files of `jsonchecker` that RFC 8259 accepts against their names, and why.
const ACCEPTED_FAILURES: [(&str, &str); 6] = [
    ("fail01_EXCLUDE.json", "section 2 allows a string outside of an object or array"),
    ("fail18_EXCLUDE.json", "section 9 allows a limit on nesting and asks for none"),
    ("fail39_EXCLUDE.json", "section 4 only recommends unique names"),
    ("fail41_toolarge.json", "section 6 has no limit for an integer"),
    ("fail60.json", "section 6 has no limit for an exponent"),
    ("fail73.json", "section 6 has no limit for a number"),
];

/// The inputs of `minefield`, a copy of the suite in [`json_test_suite`](crate::json_test_suite).
const MINEFIELD: usize = 318;

// V8 accepts 10 files more. Each has an escape that names half of a surrogate pair.
#[test]
fn every_parser_agrees_on_the_files_of_simdjson_data() {
    let Some(directory) = fetched("simdjson-data") else { return };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(169, 1744);
}

#[test]
fn every_parser_agrees_on_the_files_of_simdjson() {
    let Some(directory) = fetched("simdjson/jsonexamples") else { return };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(4, 0);
}

/// Of the six lines that are refused, one has a `}` in the place of a `]`. The other five are the pieces of the first
/// value in `pass01.ndjson`, which stands on six lines. Its fourth line is a text of its own.
#[test]
fn every_parser_agrees_on_each_line_of_the_streams() {
    let Some(directory) = fetched("simdjson-data") else { return };
    let mut verdicts = Verdicts::default();
    for file in below(&directory).unwrap().into_iter().filter(|file| file.has_extension(&["ndjson"])) {
        for (index, line) in str::from_utf8(&file.text).unwrap().lines().enumerate() {
            verdicts.add(&format!("{}:{}", file.name, index + 1), line.as_bytes());
        }
    }
    verdicts.assert_counts(809, 6);
}

#[test]
fn a_file_is_accepted_or_refused_as_its_name_says() {
    let Some(directory) = fetched("simdjson-data/jsonchecker") else { return };
    let files = json_below(&directory).unwrap();
    let (minefield, others): (Vec<_>, Vec<_>) = files
        .iter()
        .filter(|file| !file.name.starts_with("adversarial/"))
        .partition(|file| file.name.contains('/'));
    let minefield = Verdicts::of(minefield);
    let accepted = |answers: &[String], prefix: &str| answers.iter().filter(|name| name.starts_with(prefix)).cloned().collect::<Vec<_>>();
    assert_eq!(minefield.accepted.len() + minefield.refused.len(), MINEFIELD);
    assert_eq!(
        (
            accepted(&minefield.accepted, "minefield/n_").len(),
            accepted(&minefield.refused, "minefield/y_").len()
        ),
        (0, 0)
    );

    let checker = Verdicts::of(others);
    assert_eq!(accepted(&checker.accepted, "fail"), ACCEPTED_FAILURES.map(|(name, _)| name));
    assert_eq!(accepted(&checker.refused, "pass"), Vec::<String>::new());
}
