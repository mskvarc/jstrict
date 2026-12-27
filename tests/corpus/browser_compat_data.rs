//! The compatibility data of MDN: real files with many members, deep paths and keys of every kind.

use crate::{
    files::{fetched, json_below},
    verdicts::Verdicts,
};

/// The files with data. The settings of the project beside them are not fetched.
const FILES: usize = 3153;

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = fetched("browser-compat-data") else { return };
    Verdicts::of(&json_below(&directory).unwrap()).assert_counts(FILES, 0);
}
