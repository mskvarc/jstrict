//! What every parser says about the texts of a suite.

use std::panic::catch_unwind;

use jstrict_oracles::{
    equality,
    reference,
    representations,
    subject::{SUBJECT, every_parser},
};
use serde_json::Value;

use crate::files::File;

/// The answers to the texts of a suite.
#[derive(Default)]
pub(crate) struct Verdicts {
    /// The names of the texts that the reference accepts.
    pub(crate) accepted: Vec<String>,
    /// The names of the texts that it refuses.
    pub(crate) refused: Vec<String>,
    /// What a parser does otherwise without a known reason.
    faults: Vec<String>,
}

impl Verdicts {
    /// The answers to the files of a suite.
    pub(crate) fn of<'a>(files: impl IntoIterator<Item = &'a File>) -> Verdicts {
        let mut verdicts = Verdicts::default();
        for file in files {
            verdicts.add(&file.name, &file.text);
        }
        verdicts
    }

    /// Adds the answers to one text.
    pub(crate) fn add(&mut self, name: &str, text: &[u8]) {
        let expected = reference::read(text);
        let names = if expected.is_ok() { &mut self.accepted } else { &mut self.refused };
        names.push(name.to_owned());
        if catch_unwind(|| representations::assert_alike(text)).is_err() {
            self.faults.push(format!("{name}: a document and its value are not read alike"));
        }
        for parser in every_parser() {
            for difference in parser.unexplained(text, &expected) {
                let mut difference = format!("{name}: {} {difference:?}", parser.name);
                difference.truncate(difference.floor_char_boundary(500));
                self.faults.push(difference);
            }
        }
    }

    /// Fails if a parser differs from the reference for no known reason.
    pub(crate) fn assert_agreement(&self) {
        let shown = self.faults.get(..20).unwrap_or(&self.faults).join("\n");
        assert!(
            self.faults.is_empty(),
            "{} differences without a reason, among them\n{shown}",
            self.faults.len()
        );
    }

    /// Fails if a parser differs from the reference for no known reason, or if the suite has other numbers of accepted
    /// and refused texts.
    pub(crate) fn assert_counts(&self, accepted: usize, refused: usize) {
        self.assert_agreement();
        assert_eq!((self.accepted.len(), self.refused.len()), (accepted, refused), "accepted and refused texts");
    }
}

/// Whether the parser under test accepts a text.
pub(crate) fn accepts(text: &[u8]) -> bool {
    (SUBJECT.parser.read)(text).is_some()
}

/// Whether two values of a suite are equal. Fails if jstrict and the reference answer differently.
pub(crate) fn equal(left: &Value, right: &Value) -> bool {
    let (left, right) = (left.to_string(), right.to_string());
    let expected = equality::equal_texts(left.as_bytes(), right.as_bytes());
    assert_eq!((SUBJECT.equal)(left.as_bytes(), right.as_bytes()), expected, "{left} == {right}");
    expected.unwrap()
}
