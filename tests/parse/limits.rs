//! What the options refuse, on random texts and against a slow reader that checks each key, each bracket and each value as it
//! comes.

use std::env;

use jstrict_oracles::{
    reference::{self, Limits},
    subject::SUBJECT,
};
use proptest::{collection::vec, option, prelude::*, sample::select, test_runner::TestCaseError};

/// A value whose objects have few different keys, some of them written in two ways, and now and then many members.
pub(crate) fn value() -> impl Strategy<Value = String> {
    let leaf = select(vec!["0", "-1.5e3", "null", "true", "false", "\"a\"", "[]", "{}", " \"\\n\" "]).prop_map(String::from);
    leaf.prop_recursive(5, 60, 8, |inner| {
        let key = select(vec!["\"a\"", "\"b\"", "\"c\"", "\"d\"", "\"\\u0061\"", "\"\"", "\"abcdefgh\"", "\"abcdefgi\""]);
        let object = vec((key, inner.clone()), 0..5);
        let array = vec(inner.clone(), 0..5);
        let large = (30_usize..70, 0_usize..80, inner);
        // A document has an index from 128 members on.
        let larger = (120_usize..140, 0_usize..150, Just(String::from("0")));
        prop_oneof![
            4 => object.prop_map(|members| {
                let members: Vec<_> = members.into_iter().map(|(key, value)| format!("{key}:{value}")).collect();
                format!("{{{}}}", members.join(","))
            }),
            2 => array.prop_map(|items| format!("[{}]", items.join(", "))),
            1 => prop_oneof![large, larger].prop_map(|(count, again, value)| {
                let name = |number: usize| if number == again { 3 } else { number };
                let members: Vec<_> = (0..count).map(|number| format!("\"{}\":{value}", name(number))).collect();
                format!("{{{}}}", members.join(","))
            }),
        ]
    })
}

/// A piece that takes the place of the bytes from one place on, which are counted in thousandths of the text.
pub(crate) fn change() -> impl Strategy<Value = Option<(usize, usize, &'static str)>> {
    let piece = select(vec!["", "}", "]", "[", "{", ",", ":", "\"", "\"a\"", "x", "\\", "\u{e9}", "\u{0}"]);
    option::of((0_usize..1000, 0_usize..3, piece))
}

/// jstrict finds the fault of the reference in `text`, or reads what it reads.
fn check(text: &[u8], limits: Limits) -> Result<(), TestCaseError> {
    let expected = reference::read_within(text, limits);
    prop_assert_eq!((SUBJECT.read_within)(text, limits), expected);
    Ok(())
}

/// How many random texts are tried. `PROPTEST_CASES` sets another number.
pub(crate) fn texts() -> ProptestConfig {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok());
    ProptestConfig::with_cases(cases.unwrap_or(2_000))
}

proptest! {
    #![proptest_config(texts())]

    #[test]
    fn a_random_text_has_the_fault_that_a_slow_reader_finds(
        value in value(),
        change in change(),
        levels in option::of(0_usize..7),
        values in option::of(0_usize..40),
        unique_keys in any::<bool>(),
        is_cut in any::<bool>(),
    ) {
        let limits = Limits { levels, values, unique_keys };
        let mut bytes = value.into_bytes();
        check(&bytes, limits)?;
        if let Some((place, length, piece)) = change {
            let start = bytes.len() * place / 1000;
            let end = if is_cut { bytes.len() } else { (start + length).min(bytes.len()) };
            bytes.splice(start..end, piece.bytes());
            check(&bytes, limits)?;
            // The first byte of a character of two bytes.
            bytes.insert(start, 0xc3);
            check(&bytes, limits)?;
        }
    }
}
