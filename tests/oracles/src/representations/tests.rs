//! Texts with everything that the methods tell apart.

use crate::representations::assert_alike;

#[test]
fn scalars_are_read_alike() {
    for text in [" null ", "true", "false", r#""""#, r#""a\n\ud83d\ude00""#, "\t\"\u{e9}\"\n"] {
        assert_alike(text.as_bytes());
    }
}

#[test]
fn numbers_turn_into_the_same_types() {
    let numbers = "[0, -0, 1.0, 1e3, 0.1, 1.5, -128, 255, 256, 65535, 4294967296, 18446744073709551616, 1e39, 1e400, 1e-400, 1e999999999999999999999]";
    assert_alike(numbers.as_bytes());
}

#[test]
fn containers_in_containers_are_read_alike() {
    assert_alike(br#"[ [ ] ,[[]], {}, { "a" : [ { "b":{ } } ,1 ] , "c": "d" },[2]]"#);
}

#[test]
fn duplicate_keys_are_found_alike_with_and_without_an_index() {
    let members = |count: usize| {
        (0..count)
            .map(|number| format!(r#""{}": [{number}], "#, number % 40))
            .collect::<Vec<_>>()
            .concat()
    };
    for count in [0, 1, 39, 41, 100] {
        let members = members(count);
        assert_alike(format!("{{{members}\"\": {{{members}\"\\u0030\": 0, \"\\u0030\\n\":\n1}}}}").as_bytes());
    }
}

#[test]
fn places_behind_other_characters_and_on_other_lines_are_checked() {
    assert_alike("{\"\u{e9}\": [\"\u{20ac}\u{1d11e}\", 1],\r\n \"b\": \"\u{e9}\", \"c\":\n\n\t{}}".as_bytes());
}

#[test]
fn a_text_that_is_refused_has_nothing_to_compare() {
    assert_alike(b"[1,]");
}

/// Every array holds the next one, so the text of only some of them is parsed again.
#[test]
fn deep_containers_are_read_alike() {
    let levels = 5_000;
    assert_alike(["[".repeat(levels), "]".repeat(levels)].concat().as_bytes());
    assert_alike([r#"{"a":"#.repeat(levels), "0".to_owned(), "}".repeat(levels)].concat().as_bytes());
}
