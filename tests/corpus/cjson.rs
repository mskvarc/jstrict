//! The documents that cJSON, a parser in C, is tested with, each beside the text that cJSON writes for it.

use jstrict_oracles::{equality, subject::SUBJECT};

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

/// The documents. Each has a second file with the text of cJSON.
const DOCUMENTS: usize = 10;

#[test]
fn a_document_has_the_value_of_the_text_that_cjson_writes() {
    let Some(directory) = fetched("cjson/tests/inputs") else { return };
    let files = below(&directory).unwrap();
    let mut documents = 0;
    for written in files.iter().filter(|file| file.has_extension(&["expected"])) {
        documents += 1;
        let name = written.name.strip_suffix(".expected").unwrap();
        let input = files.iter().find(|file| file.name == name).unwrap();
        let expected = equality::equal_texts(&input.text, &written.text);
        assert_eq!((expected, (SUBJECT.equal)(&input.text, &written.text)), (Some(true), Some(true)), "{name}");
    }
    assert_eq!(documents, DOCUMENTS);
    // The one that is refused is a page of HTML.
    Verdicts::of(&files).assert_counts(2 * DOCUMENTS, 1);
}
