use crate::scan::{
    at_every_level,
    children::{Child, Children, EndOfContainer},
    level::{Level, Task},
    structure::Marks,
};
use alloc::{format, string::String, vec, vec::Vec};
use core::iter;
use jstrict_oracles::pairs::Random;

/// Goes through a container one byte after the other, and returns its parts.
fn slow_children(text: &str) -> Vec<Child<'_>> {
    let (mut children, mut at) = (vec![], 1);
    while let Some(byte) = text.as_bytes().get(at) {
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' | b',' | b':' => at += 1,
            b']' | b'}' => break,
            _ => {
                let end = slow_end(text.as_bytes(), at);
                let text = text.get(at..end).unwrap();
                let has_escape = text.starts_with('"') && text.contains('\\');
                children.push(Child { text, has_escape });
                at = end;
            }
        }
    }
    children
}

/// Returns the offset behind the value at `at`.
fn slow_end(text: &[u8], mut at: usize) -> usize {
    let mut open = 0;
    loop {
        match text.get(at) {
            Some(b'"') => {
                at += 1;
                while text[at] != b'"' {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            Some(b'[' | b'{') => (open, at) = (open + 1, at + 1),
            Some(b']' | b'}') if open > 0 => (open, at) = (open - 1, at + 1),
            Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b':' | b']' | b'}') | None if open == 0 => return at,
            Some(_) => {
                at += 1;
                if open == 0 {
                    continue;
                }
            }
            None => return at,
        }
        if open == 0 {
            return at;
        }
    }
}

/// Returns the parts that a walk finds. The key of a member and its value are two of them.
fn children(text: &str) -> Vec<Child<'_>> {
    let (mut children, mut found) = (Children::of(text), vec![]);
    if text.starts_with('[') {
        found.extend(iter::from_fn(|| children.item()));
        assert_eq!(children.item(), None, "{text}");
    } else {
        found.extend(iter::from_fn(|| children.member()).flat_map(|(key, value)| [key, value]));
        assert_eq!(children.member(), None, "{text}");
    }
    found
}

/// Appends whitespace, or none.
fn space(text: &mut String, random: &mut Random) {
    if random.below(4) == 0 {
        (0..random.below(20)).for_each(|_| text.push([' ', '\n', '\t', '\r'][random.below(4)]));
    }
}

/// Appends a string whose bytes look like the end of a string or of a container.
fn string(text: &mut String, random: &mut Random) {
    /// Most strings are of one kind. With backslashes alone, their runs cross from one block to the next.
    const INSIDE: [&[&str]; 4] = [&["a", "]", "[", "}", "{", r#"\""#, r"\\", "\u{e9}", ",", ":"], &[r"\\"], &[r#"\""#], &["a"]];
    let (inside, longest) = (INSIDE[random.below(4)], [4, 12, 90][random.below(3)]);
    let length = random.below(longest);
    text.push('"');
    (0..length).for_each(|_| text.push_str(inside[random.below(inside.len())]));
    text.push('"');
}

/// Appends a value with up to `levels` levels.
fn value(text: &mut String, random: &mut Random, levels: usize) {
    match random.below(if levels == 0 { 3 } else { 6 }) {
        0 => text.push_str(["null", "true", "-1.5e+3", "0", "12345678901234567890"][random.below(5)]),
        1 | 2 => string(text, random),
        kind => {
            let (open, close) = if kind == 3 { ('[', ']') } else { ('{', '}') };
            text.push(open);
            space(text, random);
            let most = [1, 3, 9][random.below(3)];
            for number in 0..random.below(most) {
                if number > 0 {
                    text.push(',');
                    space(text, random);
                }
                if kind > 3 {
                    string(text, random);
                    space(text, random);
                    text.push(':');
                    space(text, random);
                }
                value(text, random, levels - 1);
                space(text, random);
            }
            text.push(close);
        }
    }
}

/// Returns a random JSON text of a container.
fn container(random: &mut Random) -> String {
    loop {
        let (mut text, levels) = (String::new(), 1 + random.below(5));
        value(&mut text, random, levels);
        if text.starts_with(['[', '{']) {
            return text;
        }
    }
}

#[test]
fn a_walk_finds_what_a_walk_byte_by_byte_finds() {
    let mut random = Random::new(7);
    for _ in 0..if cfg!(miri) { 40 } else { 20_000 } {
        let text = container(&mut random);
        assert_eq!(children(&text), slow_children(&text), "{text}");
    }
}

/// Compares the marks and the end of a container at one level with a walk over the bytes.
#[derive(Clone, Copy)]
struct Same<'t>(&'t str);

impl Task for Same<'_> {
    type Answer = ();

    fn at<L: Level>(self, level: L) {
        let Same(text) = self;
        let (mut children, mut expected, mut in_string, mut is_escaped) = (Children::of(text), vec![], false, false);
        for block in text.as_bytes().chunks(64) {
            let mut marks = Marks::NONE;
            for (position, byte) in block.iter().enumerate() {
                let bit = 1 << position;
                match byte {
                    b'"' if !is_escaped => {
                        marks.quotes |= bit;
                        in_string = !in_string;
                    }
                    b'[' | b'{' if !in_string => marks.opening |= bit,
                    b']' | b'}' if !in_string => marks.closing |= bit,
                    _ => {}
                }
                marks.backslashes |= if *byte == b'\\' { bit } else { 0 };
                is_escaped = *byte == b'\\' && !is_escaped;
            }
            expected.push(marks);
        }
        for expected in expected {
            children.load(level);
            assert_eq!(children.marks, expected, "{text}");
        }
        let whole = EndOfContainer {
            children: &mut Children::of(text),
            open: 0,
        };
        assert_eq!(whole.at(level), slow_end(text.as_bytes(), 0), "{text}");
    }
}

#[test]
fn every_level_marks_the_same_bytes_and_finds_the_same_end() {
    let mut random = Random::new(11);
    for _ in 0..if cfg!(miri) { 20 } else { 10_000 } {
        let mut text = container(&mut random);
        text.push_str(["", ",", "]", r#","b"]"#][random.below(4)]);
        at_every_level(Same(&text));
    }
}

/// The end of the first item is at every position of a block, with whatever is around it.
#[test]
fn an_item_ends_at_every_position() {
    for length in (0..200).step_by(if cfg!(miri) { 7 } else { 1 }) {
        let filler = "a".repeat(length);
        for item in [
            format!("\"{filler}\""),
            format!("\"{filler}\\\"\""),
            format!("\"{filler}\\\\\""),
            format!("{{\"{filler}]\":[{{\"}}\":[1,{{}}]}}]}}"),
            format!("[{}{}]", "[".repeat(length), "]".repeat(length)),
            format!("[{} null ]", " ".repeat(length)),
            format!("1{}", "0".repeat(length)),
        ] {
            let text = format!("[{item},[],\"\\\\\", {item} ]");
            let found: Vec<_> = children(&text).into_iter().map(|child| child.text).collect();
            assert_eq!(found, [&item, "[]", r#""\\""#, &item], "{text}");
        }
    }
}

/// A `RawValue` is always JSON, so no caller gets here. The walk must still end, inside of the text.
#[test]
fn a_text_that_is_no_json_gives_parts_of_itself() {
    const PIECES: [&str; 12] = ["[", "]", "{", "}", "\"", "\\", ",", ":", " ", "1", "\u{e9}", "aaaaaaaaaaaaaaaaaaaaaaa"];
    let mut random = Random::new(13);
    for _ in 0..if cfg!(miri) { 100 } else { 50_000 } {
        let text: String = (0..random.below(60)).map(|_| PIECES[random.below(PIECES.len())]).collect();
        let (mut items, mut members) = (Children::of(&text), Children::of(&text));
        let items: Vec<_> = iter::from_fn(|| items.item()).take(text.len() + 1).collect();
        let length: usize = items.iter().map(|item| item.text.len().max(1)).sum();
        assert!(length <= text.len(), "{text}");
        let members: Vec<_> = iter::from_fn(|| members.member()).take(text.len() + 1).collect();
        let length: usize = members.iter().map(|(key, value)| key.text.len().max(1) + value.text.len().max(1)).sum();
        assert!(length <= text.len(), "{text}");
    }
}
