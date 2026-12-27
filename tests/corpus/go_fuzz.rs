//! The inputs that fuzzing of Go's `encoding/json` has collected.

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

// V8 accepts 32 files more. Each has an escape that names half of a surrogate pair.
#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = fetched("go-fuzz/json/corpus") else { return };
    Verdicts::of(&below(&directory).unwrap()).assert_counts(1354, 374);
}
