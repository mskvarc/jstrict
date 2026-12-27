//! The compact and the indented text of the values in `tests/data/golden/`, which are written by hand.
//!
//! `name.json` has a value with whitespace and escapes that a writer does not use, `name.compact.json` its compact text
//! and `name.indented.json` its indented one. None ends with a line feed.

use std::fs;

use jstrict_oracles::{
    layout::{self, Layout},
    reference,
    subject::every_parser,
};

/// The values.
const VALUES: [&str; 4] = ["containers", "escapes", "kinds", "members"];

/// A golden file.
fn golden(name: &str) -> String {
    fs::read_to_string(format!("{}/tests/data/golden/{name}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn a_value_has_the_golden_texts() {
    for name in VALUES {
        let text = golden(name);
        let expected = reference::read(text.as_bytes());
        for (layout, suffix) in [(Layout::Compact, "compact"), (Layout::Indented, "indented")] {
            let written = layout::write(&expected.as_ref().unwrap().events, layout).unwrap();
            assert_eq!(written, golden(&format!("{name}.{suffix}")), "{name}, {suffix}");
        }
        // The text of each parser is compared with that of the reference.
        for parser in every_parser() {
            assert_eq!(parser.unexplained(text.as_bytes(), &expected), [], "{} on {name}", parser.name);
        }
    }
}
