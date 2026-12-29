//! The way of a text without a fault, which is one function for each level, against the way of any text, which goes step
//! by step.

use crate::{
    document::{ROOT, Table},
    parse::{
        build::{Uncounted, ValuesLeft},
        faultless::{Bounds, CheckText, Input, ReadDocument, ReadValue, Unbounded, Within},
        limits::{DuplicateKeys, Limits},
        padded::{Padded, StackRoom, Utf8},
        parser::tests::changed_texts::changed,
        read::read_nodes,
    },
    scan::{
        at_every_level,
        level::{Level, Task},
    },
    value::Value,
    value_ref::value_of_nodes,
};
use alloc::format;
use jstrict_oracles::pairs::Random;

/// Reads a text at a level as if it had no fault, and compares the answers with those of the other way.
#[derive(Clone, Copy)]
struct SameAnswer<'t> {
    /// The text.
    bytes: &'t [u8],
    /// What it's refused for besides a fault.
    limits: Limits,
    /// The text and its nodes, or `None` if it's refused.
    nodes: Option<(&'t Padded, &'t Table)>,
    /// The value of these nodes.
    value: Option<&'t Value>,
}

impl Task for SameAnswer<'_> {
    type Answer = ();

    fn at<L: Level>(self, level: L) {
        let limits = self.limits;
        match (limits.max_depth, limits.max_values) {
            (None, None) => self.within(|| Unbounded, level),
            (levels, None) => self.within(|| Within::new(levels, Uncounted), level),
            (levels, Some(values)) => self.within(|| Within::new(levels, ValuesLeft(values)), level),
        }
    }
}

impl SameAnswer<'_> {
    /// Does the same with the part of the limits that the parser core looks after.
    fn within<W: Bounds, L: Level>(self, bounds: impl Fn() -> W, level: L) {
        let SameAnswer { bytes, limits, nodes, value } = self;
        let mut buffer = str::from_utf8(bytes).ok().map(|text| Padded::copy(text).unwrap());
        for text in [Input::Bytes(bytes), Input::Owned(&mut buffer)] {
            let bounds = bounds();
            let document = ReadDocument { text, limits, bounds }.at(level);
            assert_eq!(
                document.as_ref().map(|document| (document.source(), document.table())),
                nodes.map(|(text, table)| (text.text(), table)),
                "{bytes:x?}"
            );
        }
        if !limits.need_nodes() {
            let bounds = bounds();
            assert_eq!(ReadValue { bytes, bounds }.at(level).as_ref(), value, "{bytes:x?}");
        }
        if !limits.need_nodes() && !limits.need_counting() {
            assert_eq!(CheckText::Bytes(bytes, Utf8::Unknown).at(level), nodes.is_some(), "{bytes:x?}");
        }
    }
}

/// Reads `bytes` both ways, at every level. Returns whether they are a text within the limits.
fn is_the_same(bytes: &[u8], limits: Limits) -> bool {
    let nodes = read_nodes(bytes, limits).ok();
    let nodes = nodes.as_ref().map(|(text, (table, _))| (text, table));
    let value = nodes.map(|(text, table)| value_of_nodes(text.text(), table, ROOT).unwrap());
    at_every_level(SameAnswer {
        bytes,
        limits,
        nodes,
        value: value.as_ref(),
    });
    nodes.is_some()
}

#[test]
fn a_changed_text_is_read_or_refused_the_same_way() {
    let texts = if cfg!(miri) { 40 } else { 50_000 };
    let (mut random, mut accepted) = (Random::new(6), 0);
    for _ in 0..texts {
        let mut bytes = changed(&mut random).into_bytes();
        if random.below(4) == 0
            && let Some(byte) = {
                let position = random.below(bytes.len() + 1);
                bytes.get_mut(position)
            }
        {
            *byte |= 0x80;
        }
        let mut limits = Limits::NONE;
        match random.below(4) {
            0 => limits.max_depth = Some(random.below(5)),
            1 => limits.max_values = Some(random.below(30)),
            2 => (limits.max_depth, limits.max_values) = (Some(random.below(5)), Some(random.below(30))),
            _ => {}
        }
        if random.below(4) == 0 {
            limits.duplicate_keys = DuplicateKeys::Reject;
        }
        accepted += usize::from(is_the_same(&bytes, limits));
    }
    assert!(accepted > texts / 50, "{accepted} of {texts} texts are JSON");
}

/// A text up to a certain length is copied to the stack for a value and for a check.
#[test]
fn a_text_around_the_length_of_the_room_on_the_stack_is_read_the_same_way() {
    let longest = StackRoom::LONGEST;
    let lengths = [0, 1, 63, 64, 65, longest - 2, longest - 1, longest, 5_000];
    for length in lengths.into_iter().take(if cfg!(miri) { 8 } else { 9 }) {
        let long = "a".repeat(length);
        let ends = ["\"", "\u{e9}\"", "", "\\", "\n\"", "\\n\"", "\",", "\" "];
        for end in ends.into_iter().step_by(if cfg!(miri) { 3 } else { 1 }) {
            is_the_same(format!("\"{long}{end}").as_bytes(), Limits::NONE);
            is_the_same(format!("{:length$}[\"{end}]", "").as_bytes(), Limits::NONE);
        }
        is_the_same([long.as_bytes(), b"\xff"].concat().as_slice(), Limits::NONE);
    }
}
