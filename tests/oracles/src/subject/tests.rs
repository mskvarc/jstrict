//! Which parsers the suites meet.

use super::{SUBJECT, every_parser};
use crate::parsers::{Keeps, PARSERS};

#[test]
fn the_subject_comes_first_and_every_other_parser_once() {
    let names: Vec<_> = every_parser().map(|parser| parser.name).collect();
    assert_eq!(names.first(), Some(&SUBJECT.parser.name));
    for parser in PARSERS {
        assert_eq!(names.iter().filter(|name| **name == parser.name).count(), 1, "{}", parser.name);
    }
}

#[test]
fn the_subject_promises_to_keep_everything() {
    assert_eq!(SUBJECT.parser.keeps, Keeps::Everything);
}

#[test]
fn the_subject_says_why_it_refuses_a_text() {
    assert!((SUBJECT.parser.fault)(b"[1,]").is_some());
}
