//! The test files of JSON Schema Store: real settings of hundreds of programs, and settings that a program refuses for what
//! they mean. Both are JSON.

use crate::{
    files::{fetched, json_below},
    verdicts::Verdicts,
};

/// The directories and the number of files in each.
const DIRECTORIES: [(&str, usize); 2] = [("schemastore/src/test", 1719), ("schemastore/src/negative_test", 1032)];

#[test]
fn every_parser_agrees_with_the_reference() {
    for (directory, files) in DIRECTORIES {
        let Some(directory) = fetched(directory) else { return };
        Verdicts::of(&json_below(&directory).unwrap()).assert_counts(files, 0);
    }
}
