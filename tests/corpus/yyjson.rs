//! The suite of yyjson, a parser in C that can read more than JSON. The name of a file has a flag for each extension that
//! the file needs.

use jstrict_oracles::{layout::Layout, subject::SUBJECT};

use crate::{
    files::{below, fetched, json_below},
    verdicts::{Verdicts, accepts},
};

/// The flag of a file that is JSON and has a number that only a text can keep.
const LONG_NUMBER: &str = "(bignum)";

/// The files of the copy of `JSON_checker` that RFC 8259 accepts against their names, as in the suite itself.
const ACCEPTED_NOW: [&str; 2] = ["fail01_EXCLUDE.json", "fail18_EXCLUDE.json"];

/// The lines of all files of numbers, and those that are a JSON number.
const NUMBERS: (usize, usize) = (30_294, 29_385);

/// The JSON numbers in the files whose flag says that they are past the range of a double.
const PAST_THE_RANGE: usize = 14;

#[test]
fn a_file_without_an_extension_is_accepted_and_every_other_one_refused() {
    let Some(directory) = fetched("yyjson/test/data/json/test_yyjson") else {
        return;
    };
    let verdicts = Verdicts::of(&json_below(&directory).unwrap());
    verdicts.assert_counts(20, 192);
    let needs_an_extension = |name: &String| name.replace(LONG_NUMBER, "").contains('(');
    assert_eq!(
        verdicts.accepted.iter().filter(|name| needs_an_extension(name)).collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
    assert_eq!(
        verdicts.refused.iter().filter(|name| !needs_an_extension(name)).collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
}

/// RFC 8259 section 8.1 allows UTF-8 alone, and lets a parser refuse a byte order mark.
#[test]
fn a_text_in_another_encoding_is_refused() {
    let Some(directory) = fetched("yyjson/test/data/json/test_encoding") else {
        return;
    };
    let verdicts = Verdicts::of(&json_below(&directory).unwrap());
    verdicts.assert_counts(1, 9);
    assert_eq!(verdicts.accepted, ["utf8.json"]);
}

#[test]
fn a_compact_text_is_written_as_it_was() {
    let Some(directory) = fetched("yyjson/test/data/json/test_roundtrip") else {
        return;
    };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(48, 0);
    for file in &files {
        let written = (SUBJECT.parser.write)(&file.text, Layout::Compact);
        assert_eq!(written.as_deref().map(str::as_bytes), Some(file.text.trim_ascii()), "{}", file.name);
    }
}

#[test]
fn a_file_of_the_copy_of_json_checker_has_the_answer_of_its_name() {
    let Some(directory) = fetched("yyjson/test/data/json/test_checker") else {
        return;
    };
    let verdicts = Verdicts::of(&json_below(&directory).unwrap());
    verdicts.assert_counts(3 + ACCEPTED_NOW.len(), 33 - ACCEPTED_NOW.len());
    assert_eq!(
        verdicts.accepted.iter().filter(|name| name.starts_with("fail")).collect::<Vec<_>>(),
        ACCEPTED_NOW
    );
}

#[test]
fn a_line_is_a_number_as_the_name_of_its_file_says_and_has_the_nearest_floats() {
    let Some(directory) = fetched("yyjson/test/data/num") else { return };
    let (mut lines, mut numbers, mut past_the_range) = (0, 0, 0);
    for file in below(&directory).unwrap().iter().filter(|file| file.has_extension(&["txt"])) {
        let is_json = !file.name.contains("(ext)") && !file.name.contains("(fail)") && !file.name.starts_with("literal");
        // A line with a `#` says where the numbers below it are from.
        for line in str::from_utf8(&file.text)
            .unwrap()
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            lines += 1;
            assert_eq!(accepts(line.as_bytes()), is_json, "{}: {line}", file.name);
            if is_json {
                numbers += 1;
                let double = line.parse::<f64>().ok().filter(|double| double.is_finite());
                let single = line.parse::<f32>().ok().filter(|single| single.is_finite());
                let read = ((SUBJECT.read_double)(line), (SUBJECT.read_single)(line));
                assert_eq!(read, (double, single), "{}: {line}", file.name);
                if file.name.contains("(inf)") {
                    past_the_range += 1;
                    assert_eq!(double, None, "{}: {line}", file.name);
                }
            }
        }
    }
    assert_eq!((lines, numbers), NUMBERS);
    assert_eq!(past_the_range, PAST_THE_RANGE);
}
