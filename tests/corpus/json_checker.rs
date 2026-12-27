//! The `JSON_checker` suite of json.org, which is older than RFC 8259.

use jstrict_oracles::{event::depth, reference};

use crate::{
    files::{below, fetched, json_below},
    verdicts::Verdicts,
};

/// The files that RFC 8259 accepts against their names. `fail1` is a string outside of an object or array, which RFC 4627
/// did not allow, and `fail18` has 20 levels, one more than the suite wants.
const ACCEPTED_NOW: [&str; 2] = ["fail1.json", "fail18.json"];

/// The same for the copy in Ruby's `json`, which has its own files for some of the faults. Its `fail18` has 101 levels.
const ACCEPTED_NOW_OF_RUBY: [&str; 2] = ["fail18.json", "obsolete_fail1.json"];

#[test]
fn a_file_is_accepted_or_refused_as_its_name_says() {
    let Some(directory) = fetched("json-org-checker/test") else { return };
    let verdicts = Verdicts::of(&below(&directory).unwrap());
    verdicts.assert_counts(3 + ACCEPTED_NOW.len(), 33 - ACCEPTED_NOW.len());
    let (passed, failed): (Vec<_>, Vec<_>) = verdicts.accepted.iter().partition(|name| name.starts_with("pass"));
    assert_eq!((passed.len(), failed), (3, ACCEPTED_NOW.map(str::to_owned).iter().collect()));
}

#[test]
fn the_file_that_is_too_deep_has_20_levels() {
    let Some(directory) = fetched("json-org-checker/test") else { return };
    let files = below(&directory).unwrap();
    let deep = files.iter().find(|file| file.name == "fail18.json").unwrap();
    assert_eq!(depth(&reference::read(&deep.text).unwrap().events), 20);
}

#[test]
fn a_file_of_the_copy_of_ruby_is_accepted_or_refused_as_its_name_says() {
    let Some(directory) = fetched("ruby-json/test/json/fixtures") else { return };
    let verdicts = Verdicts::of(&json_below(&directory).unwrap());
    verdicts.assert_counts(3 + ACCEPTED_NOW_OF_RUBY.len(), 28);
    let (passed, failed): (Vec<_>, Vec<_>) = verdicts.accepted.iter().partition(|name| name.starts_with("pass"));
    assert_eq!((passed.len(), failed), (3, ACCEPTED_NOW_OF_RUBY.map(str::to_owned).iter().collect()));
}
