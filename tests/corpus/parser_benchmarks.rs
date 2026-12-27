//! The large documents that benchmarks of JSON parsers share, up to 66 MB, and the small files beside them.

use crate::{
    files::{fetched, json_below},
    verdicts::Verdicts,
};

#[test]
fn every_parser_agrees_on_the_files_of_nativejson_benchmark() {
    assert_counts("nativejson/data", 35, 31);
}

#[test]
fn every_parser_agrees_on_the_files_of_json_benchmark() {
    assert_counts("json-benchmark/data", 35, 31);
}

#[test]
fn every_parser_agrees_on_the_files_of_yyjson_benchmark() {
    assert_counts("yyjson-benchmark/data/json", 10, 0);
}

/// Fails if a parser differs from the reference, or if the directory has other numbers of accepted and refused files.
fn assert_counts(directory: &str, accepted: usize, refused: usize) {
    let Some(directory) = fetched(directory) else { return };
    let files = json_below(&directory).unwrap();
    Verdicts::of(&files).assert_counts(accepted, refused);
}
