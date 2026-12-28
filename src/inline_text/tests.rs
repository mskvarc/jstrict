//! Texts of every length around the limit, and those whose bytes look like the mark behind a shorter one.

use crate::inline_text::{InlineText, LENGTH, SIZE, Text};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::ops::Range;

/// Whether the text is in the value itself and not in an allocation.
fn is_inline(text: &InlineText) -> bool {
    !text.is_long()
}

/// The part of `source` at `range`.
fn part_of(source: &str, range: Range<usize>) -> InlineText {
    InlineText::short(Text::part_of(source, range.clone()).unwrap()).unwrap_or_else(|| source.get(range).unwrap().into())
}

/// The text from each constructor. The last ones are cut out of a longer text that goes on behind them, with nothing
/// before the first and with a character of three bytes on both sides of the second.
fn from_everywhere(text: &str) -> [InlineText; 5] {
    let behind = "\u{e9}".repeat(SIZE);
    let between = format!("\u{20ac}{text}\u{20ac}{behind}");
    [
        text.into(),
        String::from(text).into(),
        Box::<str>::from(text).into(),
        part_of(&format!("{text}{behind}"), 0..text.len()),
        part_of(&between, 3..3 + text.len()),
    ]
}

/// Texts of `length` bytes that have a character of each length wherever it fits, among U+0000 or among letters.
fn texts(length: usize) -> Vec<String> {
    let mut texts = Vec::new();
    for character in ["\0", "a", "\u{7f}", "\u{80}", "\u{ff}", "\u{7ff}", "\u{ffff}", "\u{10ffff}"] {
        for around in ["\0", "a"] {
            let others = length.checked_sub(character.len());
            texts.extend(
                others
                    .into_iter()
                    .flat_map(|others| (0..=others).map(move |before| [&around.repeat(before), character, &around.repeat(others - before)].concat())),
            );
        }
    }
    if length == 0 {
        texts.push(String::new());
    }
    texts
}

#[test]
fn an_inline_text_takes_three_words() {
    assert_eq!(size_of::<InlineText>(), SIZE);
    assert_eq!(size_of::<InlineText>(), size_of::<[usize; 2]>() + 8);
}

#[test]
fn a_text_of_every_length_comes_back_and_a_short_one_needs_no_allocation() {
    let lengths: Vec<usize> = if cfg!(miri) {
        [0, 1, SIZE - 1, SIZE, SIZE + 1].into()
    } else {
        (0..=2 * SIZE + 1).collect()
    };
    for length in lengths {
        for text in texts(length) {
            let stays = length < SIZE || length == SIZE && !text.ends_with('\0');
            for kept in from_everywhere(&text) {
                assert_eq!(kept.as_str(), text, "{length} bytes");
                assert_eq!(is_inline(&kept), stays, "{text:?}");
                let copy = kept.clone();
                assert_eq!(String::from(kept), text);
                assert_eq!(copy.as_str(), text, "a copy of {length} bytes");
            }
        }
    }
}

/// The last byte of a short text is a length or a byte of the text. Here it is every byte that UTF-8 can end with
/// (RFC 3629 section 3): one below 0x80, or one from 0x80 to 0xBF behind 0xC2.
#[test]
fn no_last_byte_of_a_text_is_taken_for_a_length() {
    let ends = (0..=0xBF).map(char::from);
    for end in ends {
        for length in [SIZE - 1, SIZE, SIZE + 1] {
            let text = format!("{}{end}", "a".repeat(length - end.len_utf8()));
            for kept in from_everywhere(&text) {
                assert_eq!(kept.as_str(), text, "{length} bytes that end in {end:?}");
            }
        }
    }
}

/// Bytes from 0xC2 on, which are as large as a mark, stand where the mark of a short text is.
#[test]
fn a_character_that_is_cut_by_the_end_of_the_block_is_no_part_of_the_text() {
    for character in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
        for before in SIZE - 4..=SIZE {
            let source = format!("{}{character}{}", "a".repeat(before), "b".repeat(SIZE));
            assert_eq!(part_of(&source, 0..before).as_str(), "a".repeat(before));
            let whole = before + character.len();
            assert_eq!(Some(part_of(&source, 0..whole).as_str()), source.get(..whole));
        }
    }
}

/// Every constructor is tried with neighbours that are not zero.
#[test]
fn a_short_text_holds_no_byte_of_its_neighbours() {
    let source = r#"{"user":"bob","password":"hunter2-secret"}"#;
    let sources = (0..SIZE).map(|length| "a".repeat(length)).chain(["bob".into()]);
    for text in sources {
        for kept in from_everywhere(&text)
            .into_iter()
            .chain(source.find(&text).map(|start| part_of(source, start..start + text.len())))
        {
            assert!(is_inline(&kept), "{text:?} is not inline");
            let words = [kept.text.addr().to_ne_bytes(), kept.owner.addr().to_ne_bytes()].concat();
            let block = [&words[..], &kept.tail.to_ne_bytes()].concat();
            let (own, behind) = block.split_at(text.len());
            let (last, behind) = behind.split_last().unwrap();
            assert_eq!(own, text.as_bytes());
            assert!(behind.iter().all(|&byte| byte == 0), "{behind:?} stands behind {text:?}");
            assert_eq!(usize::from(last - LENGTH), text.len());
        }
    }
}

#[test]
fn a_long_text_keeps_its_buffer_on_the_way_in_and_out() {
    let long = "a".repeat(SIZE + 1);
    let boxed: Box<str> = long.as_str().into();
    let place = boxed.as_ptr();
    let kept = InlineText::from(boxed);
    assert_eq!(kept.as_str().as_ptr(), place);
    let string = String::from(kept);
    assert_eq!(string.as_ptr(), place);
    let kept = InlineText::from(string);
    assert_eq!(kept.as_str().as_ptr(), place);
    let copy = kept.clone();
    assert_ne!(copy.as_str().as_ptr(), kept.as_str().as_ptr());
    assert_eq!(copy.as_str(), kept.as_str());
}

#[test]
fn texts_compare_and_order_like_str() {
    let mut texts: Vec<String> = [0, 1, SIZE - 1, SIZE, SIZE + 1]
        .into_iter()
        .flat_map(|length| ["\0", "a", "b"].map(|letter| letter.repeat(length)))
        .collect();
    texts.extend([SIZE - 1, SIZE, SIZE + 1].map(|length| format!("{}b", "a".repeat(length - 1))));
    for left in &texts {
        for right in &texts {
            // What stands behind a short text differs here, and does not count.
            let [_, _, _, kept, _] = from_everywhere(left);
            let other = InlineText::from(right.as_str());
            assert_eq!(kept == other, left == right, "{left:?} and {right:?}");
            assert_eq!(kept.cmp(&other), left.cmp(right), "{left:?} and {right:?}");
            assert_eq!(kept.partial_cmp(&other), left.partial_cmp(right), "{left:?} and {right:?}");
        }
    }
    assert_eq!(InlineText::default().as_str(), "");
}
