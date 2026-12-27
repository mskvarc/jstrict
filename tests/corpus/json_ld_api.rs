//! The tests of the W3C JSON-LD API, which hold documents of many small shapes.

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = fetched("json-ld-api/tests") else { return };
    let files: Vec<_> = below(&directory)
        .unwrap()
        .into_iter()
        .filter(|file| file.has_extension(&["json", "jsonld"]))
        .collect();
    Verdicts::of(&files).assert_counts(2150, 0);
}
