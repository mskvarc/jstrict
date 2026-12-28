//! Which parts of a document are written by a copy of their source, and that this gives the same text.

use crate::{
    document::{Document, NodeRef, ROOT},
    value::Value,
    write::compact_source::{CompactSource, has_escape_and_no_whitespace},
};
use alloc::{format, string::String, vec, vec::Vec};

/// The tokens of the texts, one space, and strings with a space and with an escape. The writer keeps the first of the two
/// escapes and writes the other one as a solidus.
const TOKENS: [&str; 12] = ["[", "]", "{", "}", ",", ":", "1", r#""a""#, r#"" ""#, r#""\n""#, r#""\/""#, " "];

/// How many tokens a text has at most.
const LONGEST: usize = if cfg!(miri) { 2 } else { 5 };

/// Whether there is an escape in `json`, or `None` if there is whitespace between its tokens.
fn expected(json: &str) -> Option<bool> {
    let mut quoted = false;
    let is_compact = json.chars().all(|character| {
        quoted ^= character == '"';
        quoted || character != ' '
    });
    is_compact.then(|| json.contains('\\'))
}

/// Returns the text of a container by a copy of its source, or `None` if that isn't compact.
fn copied(container: NodeRef<'_>) -> Option<String> {
    let mut text = String::new();
    CompactSource::of(container)?.write(&mut text).unwrap();
    Some(text)
}

/// A document that took the copy with whitespace in it would keep that, and one that did not take it without a reason would
/// be written far slower.
#[test]
fn a_part_of_a_document_is_copied_when_it_is_compact_and_only_then() {
    let mut texts = vec![String::new()];
    let mut compact = 0;
    for _ in 0..LONGEST {
        texts = texts.iter().flat_map(|text| TOKENS.map(|token| [text, token].concat())).collect();
        for document in texts.iter().filter_map(|text| Document::parse(text).ok()) {
            for (number, node) in document.table().subtree(ROOT) {
                let source = document.source().get(node.span().range()).unwrap_or_default();
                let found = has_escape_and_no_whitespace(document.table(), number);
                assert_eq!(found, expected(source), "{source:?} in {:?}", document.source());
                if node.is_container()
                    && let Some(text) = copied(NodeRef::new(&document, number))
                {
                    // A value knows nothing of the source, so it is written part by part.
                    assert_eq!(text, format!("{}", Value::parse(source).unwrap()), "{source:?}");
                    compact += 1;
                }
            }
        }
    }
    // Two tokens, as many as Miri gets, make two containers: `[]` and `{}`.
    let least = if cfg!(miri) { 1 } else { 10 };
    assert!(compact > least, "only {compact} parts were compact");
}

/// Whether the document of `json` is written by a copy of its source.
fn is_copied(json: &str) -> bool {
    copied(NodeRef::new(&Document::parse(json).unwrap(), ROOT)).is_some()
}

/// More nodes than are looked at together, with an empty container and one with whitespace at each position.
#[test]
fn one_space_among_many_nodes_is_found() {
    let items: Vec<&str> = ["1", "[]", "[2]", "{}", r#"{"a":[]}"#].into_iter().cycle().take(24).collect();
    let text = |items: &[&str]| ["[", &items.join(","), "]"].concat();
    assert!(is_copied(&text(&items)));
    for position in 0..items.len() {
        for (whole, wide) in [("[]", "[ ]"), ("{}", "{ }"), ("[2]", "[2 ]")] {
            let mut items = items.clone();
            items[position] = whole;
            assert!(is_copied(&text(&items)));
            items[position] = wide;
            assert!(!is_copied(&text(&items)), "{items:?}");
        }
    }
}

/// The parts between two strings with an escape are longer than the buffer, just as long, and shorter.
#[test]
fn pieces_of_every_length_are_joined_to_the_same_text() {
    for length in (0..6).chain(2_030..2_060).chain([5_000]).step_by(if cfg!(miri) { 9 } else { 1 }) {
        let plain = "a".repeat(length);
        let text = format!(r#"{{"\/":["{plain}","\n{plain}"],"{plain}\u0041":"{plain}","b":"\"\u00e9"}}"#);
        let expected = format!("{{\"/\":[\"{plain}\",\"\\n{plain}\"],\"{plain}A\":\"{plain}\",\"b\":\"\\\"\u{e9}\"}}");
        assert_eq!(copied(NodeRef::new(&Document::parse(&text).unwrap(), ROOT)), Some(expected), "{length}");
    }
}
