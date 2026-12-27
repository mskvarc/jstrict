//! The suite of jsoncpp, a parser in C++. Beside most of its texts stands a list of every value with its path, which is an
//! answer of another program to what `walk` and `path` give.

use std::collections::HashMap;

use jstrict::{Document, Kind, Number, ValueRef, View};

use crate::{
    files::{File, below, fetched},
    verdicts::{Verdicts, accepts},
};

/// The texts that RFC 8259 accepts and refuses.
const TEXTS: (usize, usize) = (34, 35);

/// The texts with a list that RFC 8259 refuses although they have no comment, and why.
const NOT_JSON: [(&str, &str); 4] = [
    ("legacy_test_basic_01", "section 6 has no zero in front of another digit"),
    ("legacy_test_basic_02", "section 6 has no zero in front of another digit"),
    ("test_array_08", "section 5 has no comma in front of the bracket at the end"),
    ("test_object_05", "section 4 has no comma in front of the bracket at the end"),
];

/// The text of 2,000 arrays that jsoncpp refuses. RFC 8259 section 9 allows a limit on nesting and asks for none.
const DEEP: &str = "fail_test_stack_limit";

/// The lists of the texts that are accepted, and the values in them.
const LISTS: (usize, usize) = (33, 4414);

/// The files of the suite.
fn suite() -> Option<Vec<File>> {
    Some(below(&fetched("jsoncpp/test/data")?).unwrap())
}

/// The list that belongs to the text with this name, without its extension.
fn list<'a>(files: &'a [File], name: &str) -> Option<&'a str> {
    let list = files.iter().find(|file| file.name.strip_suffix(".expected") == Some(name))?;
    Some(str::from_utf8(&list.text).unwrap())
}

/// Whether a text has comments. A list has every comment of its text on lines of its own.
fn has_comments(list: &str) -> bool {
    list.lines().any(|line| line.starts_with("//") || line.starts_with("/*"))
}

#[test]
fn a_text_is_refused_if_its_name_says_so_or_if_it_needs_more_than_json() {
    let Some(files) = suite() else { return };
    let mut verdicts = Verdicts::default();
    for file in &files {
        let Some(name) = file.name.strip_suffix(".json") else { continue };
        verdicts.add(name, &file.text);
        let is_json = match list(&files, name) {
            None => name == DEEP,
            Some(list) => !has_comments(list) && NOT_JSON.iter().all(|(other, _)| *other != name),
        };
        assert_eq!(accepts(&file.text), is_json, "{name}");
    }
    verdicts.assert_counts(TEXTS.0, TEXTS.1);
}

#[test]
fn every_value_has_its_path_and_its_content() {
    let Some(files) = suite() else { return };
    let mut lists = (0, 0);
    for file in &files {
        let Some(name) = file.name.strip_suffix(".json") else { continue };
        let (Some(list), Ok(document)) = (list(&files, name), Document::parse(&file.text)) else {
            continue;
        };
        lists.0 += 1;
        // An empty key can give two values one path, as the list has no escapes.
        let mut listed: HashMap<&str, Vec<&str>> = HashMap::new();
        for (path, content) in list.lines().filter_map(|line| line.split_once('=')) {
            listed.entry(path).or_default().push(content);
        }
        for (path, value) in values_with_their_paths(&document) {
            lists.1 += 1;
            let contents = listed.get_mut(path.as_str()).unwrap_or_else(|| panic!("{name}: {path} is not in the list"));
            let place = contents.iter().position(|content| is_listed_as(value, content));
            let place = place.unwrap_or_else(|| panic!("{name}: {path} is {value:?} here and one of {contents:?} in the list"));
            contents.swap_remove(place);
        }
        assert!(listed.values().all(Vec::is_empty), "{name}: the list has more: {listed:?}");
    }
    assert_eq!(lists, LISTS);
}

/// Every value of a document with its path in the form of jsoncpp: a dot alone for the whole text, `.key` for a member and
/// `[0]` for an item, without escapes and without a second dot at the start.
///
/// The path is translated from the pointer of the walk, one step at a time. A pointer does not say whether a step is a place
/// or a key, so each array and object is kept with its path.
fn values_with_their_paths(document: &Document) -> Vec<(String, ValueRef<'_>)> {
    let mut containers: HashMap<String, (String, Kind)> = HashMap::new();
    let mut values = Vec::new();
    let mut walk = document.walk();
    while let Some(value) = walk.next() {
        let pointer = walk.path();
        let path = match pointer.rsplit_once('/') {
            None => ".".to_owned(),
            Some((around, step)) => {
                let (around, kind) = &containers[around];
                if *kind == Kind::Array {
                    format!("{around}[{step}]")
                } else {
                    let dot = if around.ends_with('.') { "" } else { "." };
                    format!("{around}{dot}{}", step.replace("~1", "/").replace("~0", "~"))
                }
            }
        };
        containers.insert(pointer, (path.clone(), value.kind()));
        values.push((path, value));
    }
    values
}

/// Whether `content` is what jsoncpp writes for `value`: brackets alone for an array or an object, and a string without
/// escapes.
fn is_listed_as(value: ValueRef<'_>, content: &str) -> bool {
    match value.view() {
        View::Null => content == "null",
        View::Bool(bool) => content == bool.to_string(),
        View::Number(number) => is_number(number, content),
        View::String(string) => content.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) == Some(string),
        View::Array(_) => content == "[]",
        View::Object(_) => content == "{}",
    }
}

/// Whether `content` is an integer as it is written, or 16 digits of the double nearest to `number`. One that is past the
/// range is an infinity there.
fn is_number(number: &Number, content: &str) -> bool {
    let listed: f64 = content.parse().unwrap();
    match number.to_f64_rounded() {
        None => listed.is_infinite(),
        Some(double) => number.as_str() == content || (double - listed).abs() <= double.abs() * 1e-15,
    }
}
