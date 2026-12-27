//! Strings from two collections, each as a value and as a key.

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

#[test]
fn every_parser_agrees_on_the_naughty_strings() {
    let Some(directory) = fetched("naughty-strings") else { return };
    let files = below(&directory).unwrap();
    let list = files.iter().find(|file| file.name == "blns.json").unwrap();
    let strings: Vec<String> = serde_json::from_slice(&list.text).unwrap();
    let mut verdicts = Verdicts::default();
    for string in &strings {
        add_in_both_places(&mut verdicts, string);
    }
    assert_eq!(strings.len(), 515);
    verdicts.assert_counts(2 * strings.len(), 0);
}

#[test]
fn every_parser_agrees_on_text_in_many_scripts() {
    let Some(directory) = fetched("unicode-lipsum") else { return };
    let mut verdicts = Verdicts::default();
    let (mut files, mut lines) = (0, 0);
    // The other files are in encodings that JSON does not allow.
    for file in below(&directory).unwrap().iter().filter(|file| file.name.ends_with("utf8.txt")) {
        files += 1;
        for line in str::from_utf8(&file.text).unwrap().lines() {
            lines += 1;
            add_in_both_places(&mut verdicts, line);
        }
    }
    assert_eq!((files, lines), (28, 54_217));
    verdicts.assert_counts(2 * lines, 0);
}

/// Adds the texts that have a string as an item and as a key, with the escapes that `serde_json` writes
/// and with an escape for every character.
fn add_in_both_places(verdicts: &mut Verdicts, string: &str) {
    let written = serde_json::to_string(string).unwrap();
    let escaped = string.encode_utf16().map(|unit| format!("\\u{unit:04X}")).collect::<Vec<_>>().concat();
    verdicts.add(string, format!("[{written},\"{escaped}\"]").as_bytes());
    verdicts.add(string, format!("{{{written}:0,\"{escaped}\":1}}").as_bytes());
}
