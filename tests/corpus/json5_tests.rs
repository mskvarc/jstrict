//! The parse tests of JSON5. The extension of a file says which languages it belongs to, and only `.json` stands for JSON.

use crate::{
    files::{below, fetched},
    verdicts::Verdicts,
};

/// The files that are JSON.
const ACCEPTED: usize = 25;

/// The files that are not: JSON5, other JavaScript, and what is neither.
const REFUSED: usize = 88;

/// A file with a block comment, which RFC 8259 does not have. The suite gives it the extension of JSON all the same.
const NOT_JSON: &str = "comments/irregular-block-comment.json";

#[test]
fn a_file_is_accepted_or_refused_as_its_extension_says() {
    let Some(directory) = fetched("json5-tests") else { return };
    let mut files = below(&directory).unwrap();
    files.retain(|file| file.has_extension(&["json", "json5", "js", "txt"]));
    let verdicts = Verdicts::of(&files);
    verdicts.assert_counts(ACCEPTED, REFUSED + 1);
    let is_named_json = |name: &&String| name.rsplit_once('.').is_some_and(|(_, extension)| extension == "json");
    assert_eq!(verdicts.accepted.iter().filter(is_named_json).count(), ACCEPTED);
    assert_eq!(verdicts.refused.iter().filter(is_named_json).collect::<Vec<_>>(), [NOT_JSON]);
}
