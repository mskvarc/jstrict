//! Every text of a few bytes.

use jstrict_oracles::reference::{self, Fault, FaultKind};

use crate::assert_agreement;

/// One of each kind of byte that the grammar tells apart, outside of the literal names.
const BYTES: [u8; 20] = *b"{}[]:,\"\\ \n01-+.eua\x01\xff";

/// The length of the longest texts that are tried. There are 168,421 texts of up to 4 bytes, and 3,368,421 of up to 5.
const LONGEST: usize = if cfg!(debug_assertions) { 4 } else { 5 };

/// Calls `check` with every text of up to `longest` of the [`BYTES`].
pub(crate) fn for_every_short_text(longest: usize, mut check: impl FnMut(&[u8])) {
    let mut texts = vec![Vec::new()];
    for length in 0..=longest {
        for text in &texts {
            check(text);
        }
        if length < longest {
            texts = texts.iter().flat_map(|text| BYTES.map(|byte| [text.as_slice(), &[byte]].concat())).collect();
        }
    }
}

#[test]
fn every_parser_agrees_on_every_short_text() {
    for_every_short_text(LONGEST, assert_agreement);
}

/// What stands before a fault can always be completed, or is a text already.
#[test]
fn the_reference_finds_no_fault_too_late() {
    for_every_short_text(LONGEST, |text| {
        if let Err(fault) = reference::read(text) {
            let before = reference::read(&text[..fault.offset]);
            let is_open = |fault: &Fault| fault.kind == FaultKind::UnexpectedEnd;
            assert!(
                before.as_ref().err().is_none_or(is_open),
                "{:?}: {fault:?} after {before:?}",
                String::from_utf8_lossy(text)
            );
        }
    });
}
