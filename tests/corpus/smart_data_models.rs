//! NGSI-LD and JSON-LD documents of four Smart Data Models.

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

/// The directories and the number of documents in each.
const MODELS: [(&str, usize); 4] = [("sdm-building", 26), ("sdm-environment", 120), ("sdm-parking", 31), ("sdm-weather", 26)];

#[test]
fn every_parser_agrees_with_the_reference() {
    for (model, documents) in MODELS {
        let Some(directory) = fetched(model) else { return };
        let files: Vec<_> = below(&directory)
            .unwrap()
            .into_iter()
            .filter(|file| file.has_extension(&["json", "jsonld"]))
            .collect();
        Verdicts::of(&files).assert_counts(documents, 0);
    }
}
