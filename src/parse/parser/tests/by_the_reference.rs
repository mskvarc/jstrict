//! The core against the slow parser of `tests/oracles/`. That one needs more stack for a deep text, which Miri cannot give
//! it.

use crate::{
    document::{NodeKind, Table},
    parse::{
        ParseErrorKind,
        limits::Limits,
        parser::tests::{changed_texts::changed, kind_and_start},
        read::read_nodes,
    },
};
use alloc::{borrow::ToOwned, string::String, vec, vec::Vec};
use jstrict_oracles::{
    event::{Event, Number, Reading},
    pairs::Random,
    reference::{self, Fault, FaultKind},
};

/// What the nodes of `table` say of `source`, as the reference says it.
fn reading(source: &str, table: &Table) -> Reading {
    let mut events = Vec::new();
    let mut spans = Vec::new();
    // The containers that are open: the node after each one, its event at the end, and the children it says it has.
    let mut open: Vec<(u32, Event, usize)> = Vec::new();
    for node in 0.. {
        while let Some((_, end, children)) = open.pop_if(|(after, _, _)| *after == node) {
            assert_eq!(children, 0, "{source:?}");
            events.push(end);
        }
        let Some(found) = table.node(node) else { break };
        spans.push(found.start as usize..found.end as usize);
        let text = || table.text(source, found).unwrap().to_owned();
        let is_key = matches!(found.kind(), NodeKind::Key | NodeKind::EscapedKey);
        // An object counts its keys, and an array its items.
        if let Some((_, end, children)) = open.last_mut()
            && (is_key || *end == Event::EndArray)
        {
            *children -= 1;
        }
        events.push(match found.kind() {
            NodeKind::Null => Event::Null,
            NodeKind::False => Event::Bool(false),
            NodeKind::True => Event::Bool(true),
            NodeKind::Number => Event::Number(Number::Text(text())),
            NodeKind::String | NodeKind::EscapedString => Event::String(text()),
            NodeKind::Key | NodeKind::EscapedKey => Event::Key(text()),
            NodeKind::Array | NodeKind::Object => {
                let is_array = found.kind() == NodeKind::Array;
                let (start, end) = if is_array {
                    (Event::StartArray, Event::EndArray)
                } else {
                    (Event::StartObject, Event::EndObject)
                };
                open.push((table.after(node).unwrap(), end, table.children(node).unwrap()));
                start
            }
        });
    }
    Reading { events, spans: Some(spans) }
}

/// The kind and the offset of `fault`, as an error says them.
fn expected(fault: Fault) -> (ParseErrorKind, usize) {
    let kind = match fault.kind {
        FaultKind::UnexpectedEnd => ParseErrorKind::UnexpectedEnd,
        FaultKind::Unexpected => ParseErrorKind::UnexpectedCharacter,
        FaultKind::InvalidUtf8 => ParseErrorKind::InvalidUtf8,
        FaultKind::InvalidEscape => ParseErrorKind::InvalidEscape,
        FaultKind::LoneSurrogate => ParseErrorKind::LoneSurrogate,
        FaultKind::DuplicateKey { .. } => ParseErrorKind::DuplicateKey,
        FaultKind::DepthLimit => ParseErrorKind::DepthLimit,
        FaultKind::ValueLimit => ParseErrorKind::ValueLimit,
    };
    (kind, fault.offset)
}

/// The core gives `bytes` the values, the positions and the fault that the reference finds.
fn check(bytes: &[u8]) {
    let answer = read_nodes(bytes, Limits::NONE).map(|(source, (table, _))| reading(source.text(), &table));
    assert_eq!(
        answer.as_ref().map_err(kind_and_start),
        reference::read(bytes).as_ref().map_err(|fault| expected(*fault)),
        "{:?}",
        String::from_utf8_lossy(bytes)
    );
}

#[test]
fn every_short_text_is_read_as_the_reference_reads_it() {
    let mut texts = vec![Vec::new()];
    for length in 0..=4 {
        for text in &texts {
            check(text);
        }
        if length < 4 {
            let longer = |text: &Vec<u8>| b"{}[]:,\"\\ \n01-+.eua\x01\xff".map(|byte| [text.as_slice(), &[byte]].concat());
            texts = texts.iter().flat_map(longer).collect();
        }
    }
}

#[test]
fn changed_texts_are_read_as_the_reference_reads_them() {
    let mut random = Random::new(2);
    for _ in 0..20_000 {
        let mut bytes = changed(&mut random).into_bytes();
        // A byte in place of another one is often no UTF-8, and the first fault can be on either side of it.
        if random.below(4) == 0 && !bytes.is_empty() {
            let position = random.below(bytes.len());
            bytes[position] = u8::try_from(random.below(0x100)).unwrap();
        }
        check(&bytes);
    }
}
