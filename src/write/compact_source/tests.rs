//! Which parts of a document are written by a copy of their source.

use crate::{
    document::{Document, ROOT},
    write::compact_source,
};
use alloc::{string::String, vec, vec::Vec};

/// The tokens of the texts, one space, and strings with a space and with an escape.
const TOKENS: [&str; 11] = ["[", "]", "{", "}", ",", ":", "1", r#""a""#, r#"" ""#, r#""\n""#, " "];

/// How many tokens a text has at most.
const LONGEST: usize = if cfg!(miri) { 2 } else { 5 };

/// Whether there is no whitespace between the tokens of `json`, and no escape in it.
fn is_compact(json: &str) -> bool {
    let mut quoted = false;
    json.chars().all(|character| {
        quoted ^= character == '"';
        character != '\\' && (quoted || character != ' ')
    })
}

/// A document that takes the copy with whitespace or an escape in it would keep both, and one that does not take it without
/// a reason is written far slower.
#[test]
fn a_part_of_a_document_is_copied_when_it_is_compact_and_only_then() {
    let mut texts = vec![String::new()];
    let mut compact = 0;
    for _ in 0..LONGEST {
        texts = texts.iter().flat_map(|text| TOKENS.map(|token| [text, token].concat())).collect();
        for document in texts.iter().filter_map(|text| Document::parse(text).ok()) {
            for (number, node) in document.table().subtree(ROOT) {
                let source = document.source().get(node.span().range()).unwrap_or_default();
                assert_eq!(
                    compact_source::is_compact(document.table(), number),
                    is_compact(source),
                    "{source:?} in {:?}",
                    document.source()
                );
                compact += usize::from(is_compact(source));
            }
        }
    }
    assert!(compact > 10, "only {compact} parts were compact");
}

/// Whether the document of `json` is written by a copy of its source.
fn is_copied(json: &str) -> bool {
    compact_source::is_compact(Document::parse(json).unwrap().table(), ROOT)
}

/// More nodes than are looked at together, with an empty container and one with whitespace at each position.
#[test]
fn one_space_among_many_nodes_is_found() {
    let items: Vec<&str> = ["1", "[]", "[2]", "{}", r#"{"a":[]}"#].into_iter().cycle().take(24).collect();
    let text = |items: &[&str]| ["[", &items.join(","), "]"].concat();
    assert!(is_copied(&text(&items)));
    for position in 0..items.len() {
        for (whole, wide) in [("[]", "[ ]"), ("{}", "{ }"), ("[2]", "[2 ]"), ("1", r#""\n""#)] {
            let mut items = items.clone();
            items[position] = whole;
            assert!(is_copied(&text(&items)));
            items[position] = wide;
            assert!(!is_copied(&text(&items)), "{items:?}");
        }
    }
}
