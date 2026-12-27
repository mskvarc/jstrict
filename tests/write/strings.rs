//! One string, by itself and in a value.

use jstrict::{Array, Object, Str, Value, quoted};
use proptest::{
    prelude::{any, proptest},
    string::string_regex,
};

use crate::random_values;

/// The escape of a character by RFC 8785 section 3.2.2.2, or the character.
fn escaped(character: char) -> String {
    match character {
        '\u{8}' => r"\b".to_owned(),
        '\t' => r"\t".to_owned(),
        '\n' => r"\n".to_owned(),
        '\u{c}' => r"\f".to_owned(),
        '\r' => r"\r".to_owned(),
        '"' => r#"\""#.to_owned(),
        '\\' => r"\\".to_owned(),
        '\0'..='\u{1f}' => format!("\\u{:04x}", u32::from(character)),
        other => other.to_string(),
    }
}

/// `text` has this text as a JSON string everywhere.
fn check(text: &str) {
    let expected = format!("\"{}\"", text.chars().map(escaped).collect::<String>());
    assert_eq!(quoted(text).to_string(), expected);
    assert_eq!(Value::from(text).to_string(), expected);
    assert_eq!(Array::from([text]).to_string(), format!("[{expected}]"));
    assert_eq!(Object::from([(text, Str::from(text))]).to_string(), format!("{{{expected}:{expected}}}"));
}

#[test]
fn a_character_is_escaped_at_every_place_of_a_string_of_any_length() {
    for length in 0..40 {
        for special in [
            "\0",
            "\u{1f}",
            " ",
            "!",
            "\"",
            "#",
            "/",
            "[",
            "\\",
            "]",
            "\u{7f}",
            "\u{80}",
            "\u{2028}",
            "\u{1f600}",
        ] {
            for place in 0..=length {
                check(&format!("{}{special}{}", "a".repeat(place), "z".repeat(length - place)));
            }
        }
    }
}

#[test]
fn every_character_below_a_space_has_its_escape() {
    for character in '\0'..='\u{ff}' {
        check(&character.to_string());
        check(&format!("{character}{character}\u{fc}{character}"));
    }
}

proptest! {
    #![proptest_config(random_values())]

    #[test]
    fn any_string_is_written_alike_by_itself_and_in_a_value(text in any::<String>(), dense in string_regex("[\0-\u{7f}\u{e9}]{0,80}").unwrap()) {
        check(&text);
        check(&dense);
    }
}
