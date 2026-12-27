//! NGSI-LD documents of a broker's benchmark, which are not published: entities, temporal documents and contexts.

use crate::{
    files::{File, below, local},
    verdicts::Verdicts,
};

/// The files and the number of documents in each. A file with the extension `ndjson` has one on each line.
const DOCUMENTS: [(&str, usize); 5] = [
    ("entities.ndjson", 1400),
    ("history.ndjson", 50),
    ("ngsi-ld-bench-large.jsonld", 1),
    ("ngsi-ld-bench.jsonld", 1),
    ("ngsi-ld-core-context-v1.9.jsonld", 1),
];

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(directory) = local("ngsi-ld-workload") else { return };
    let files = below(&directory).unwrap();
    assert_eq!(files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), DOCUMENTS.map(|(name, _)| name));
    for (file, (_, documents)) in files.iter().zip(DOCUMENTS) {
        let mut verdicts = Verdicts::default();
        for text in documents_of(file) {
            verdicts.add(&file.name, text);
        }
        verdicts.assert_counts(documents, 0);
    }
}

/// The documents in a file.
fn documents_of(file: &File) -> Vec<&[u8]> {
    if file.has_extension(&["ndjson"]) {
        file.text.split(|&byte| byte == b'\n').filter(|line| !line.is_empty()).collect()
    } else {
        vec![&file.text]
    }
}
