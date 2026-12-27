//! `JSONTestSuite`, whose file names say what a parser has to do, and which leaves some answers to the parser.

use jstrict::{RawValue, Value};
use jstrict_oracles::{layout::Layout, reference, subject::SUBJECT};

use crate::{
    files::{File, below, committed},
    verdicts::{Verdicts, accepts},
};

/// The files that every parser has to accept, `y_`.
const ACCEPTED: usize = 95;

/// The files that every parser has to refuse, `n_`.
const REFUSED: usize = 188;

/// RFC 8259 section 6 has no limit for numbers, and a number that is kept as text needs none.
const NUMBER: &str = "a number of any size is kept as its text";

/// RFC 8259 section 8.2 calls the behaviour unpredictable.
const SURROGATE: &str = "no text in UTF-8 can hold half of a surrogate pair";

/// RFC 8259 section 8.1.
const ENCODING: &str = "a JSON text is encoded in UTF-8";

/// The answers to the files that leave the choice to the parser, `i_`: the name, whether jstrict accepts it, and why.
#[rustfmt::skip]
const CHOICES: [(&str, bool, &str); 35] = [
    ("i_number_double_huge_neg_exp.json", true, NUMBER),
    ("i_number_huge_exp.json", true, NUMBER),
    ("i_number_neg_int_huge_exp.json", true, NUMBER),
    ("i_number_pos_double_huge_exp.json", true, NUMBER),
    ("i_number_real_neg_overflow.json", true, NUMBER),
    ("i_number_real_pos_overflow.json", true, NUMBER),
    ("i_number_real_underflow.json", true, NUMBER),
    ("i_number_too_big_neg_int.json", true, NUMBER),
    ("i_number_too_big_pos_int.json", true, NUMBER),
    ("i_number_very_big_negative_int.json", true, NUMBER),
    ("i_object_key_lone_2nd_surrogate.json", false, SURROGATE),
    ("i_string_1st_surrogate_but_2nd_missing.json", false, SURROGATE),
    ("i_string_1st_valid_surrogate_2nd_invalid.json", false, SURROGATE),
    ("i_string_UTF-16LE_with_BOM.json", false, ENCODING),
    ("i_string_UTF-8_invalid_sequence.json", false, ENCODING),
    ("i_string_UTF8_surrogate_U+D800.json", false, ENCODING),
    ("i_string_incomplete_surrogate_and_escape_valid.json", false, SURROGATE),
    ("i_string_incomplete_surrogate_pair.json", false, SURROGATE),
    ("i_string_incomplete_surrogates_escape_valid.json", false, SURROGATE),
    ("i_string_invalid_lonely_surrogate.json", false, SURROGATE),
    ("i_string_invalid_surrogate.json", false, SURROGATE),
    ("i_string_invalid_utf-8.json", false, ENCODING),
    ("i_string_inverted_surrogates_U+1D11E.json", false, SURROGATE),
    ("i_string_iso_latin_1.json", false, ENCODING),
    ("i_string_lone_second_surrogate.json", false, SURROGATE),
    ("i_string_lone_utf8_continuation_byte.json", false, ENCODING),
    ("i_string_not_in_unicode_range.json", false, ENCODING),
    ("i_string_overlong_sequence_2_bytes.json", false, ENCODING),
    ("i_string_overlong_sequence_6_bytes.json", false, ENCODING),
    ("i_string_overlong_sequence_6_bytes_null.json", false, ENCODING),
    ("i_string_truncated-utf-8.json", false, ENCODING),
    ("i_string_utf16BE_no_BOM.json", false, ENCODING),
    ("i_string_utf16LE_no_BOM.json", false, ENCODING),
    ("i_structure_500_nested_arrays.json", true, "RFC 8259 section 9 allows a limit on nesting and asks for none"),
    ("i_structure_UTF-8_BOM_empty_object.json", false, "RFC 8259 section 8.1 allows a parser to treat a byte order mark as an error"),
];

/// The values of `test_transform`, by hand: the text without its whitespace, or `None` for a string that names half of a
/// surrogate pair or is not UTF-8.
#[rustfmt::skip]
const TRANSFORMED: [(&str, Option<&str>); 22] = [
    ("number_-9223372036854775808.json", Some("[-9223372036854775808]")),
    ("number_-9223372036854775809.json", Some("[-9223372036854775809]")),
    ("number_1.0.json", Some("[1.0]")),
    ("number_1.000000000000000005.json", Some("[1.000000000000000005]")),
    ("number_1000000000000000.json", Some("[1000000000000000]")),
    ("number_10000000000000000999.json", Some("[10000000000000000999]")),
    ("number_1e-999.json", Some("[1E-999]")),
    ("number_1e6.json", Some("[1E6]")),
    ("number_9223372036854775807.json", Some("[9223372036854775807]")),
    ("number_9223372036854775808.json", Some("[9223372036854775808]")),
    ("object_key_nfc_nfd.json", Some("{\"\u{e9}\":\"NFC\",\"e\u{301}\":\"NFD\"}")),
    ("object_key_nfd_nfc.json", Some("{\"e\u{301}\":\"NFD\",\"\u{e9}\":\"NFC\"}")),
    ("object_same_key_different_values.json", Some(r#"{"a":1,"a":2}"#)),
    ("object_same_key_same_value.json", Some(r#"{"a":1,"a":1}"#)),
    ("object_same_key_unclear_values.json", Some(r#"{"a":0,"a":-0}"#)),
    ("string_1_escaped_invalid_codepoint.json", None),
    ("string_1_invalid_codepoint.json", None),
    ("string_2_escaped_invalid_codepoints.json", None),
    ("string_2_invalid_codepoints.json", None),
    ("string_3_escaped_invalid_codepoints.json", None),
    ("string_3_invalid_codepoints.json", None),
    ("string_with_escaped_NULL.json", Some(r#"["A\u0000B"]"#)),
];

#[test]
fn a_file_is_accepted_or_refused_as_its_name_says() {
    let files = below(&committed("json-test-suite/test_parsing")).unwrap();
    let with_prefix = |prefix: &str| files.iter().filter(|file| file.name.starts_with(prefix)).collect::<Vec<_>>();
    let (accepted, refused) = (with_prefix("y_"), with_prefix("n_"));
    assert_eq!(
        (accepted.len(), refused.len(), files.len()),
        (ACCEPTED, REFUSED, ACCEPTED + REFUSED + CHOICES.len())
    );
    let wrong = |files: &[&File], answer: bool| -> Vec<String> {
        files
            .iter()
            .filter(|file| accepts(&file.text) != answer || reference::read(&file.text).is_ok() != answer)
            .map(|file| file.name.clone())
            .collect()
    };
    assert_eq!(wrong(&accepted, true), Vec::<String>::new(), "refused");
    assert_eq!(wrong(&refused, false), Vec::<String>::new(), "accepted");
}

#[test]
fn a_file_that_leaves_the_choice_has_the_recorded_answer() {
    let files = below(&committed("json-test-suite/test_parsing")).unwrap();
    let answers: Vec<_> = files
        .iter()
        .filter(|file| file.name.starts_with("i_"))
        .map(|file| (file.name.as_str(), accepts(&file.text)))
        .collect();
    assert_eq!(answers, CHOICES.map(|(name, answer, _)| (name, answer)));
}

#[test]
fn a_raw_value_has_the_answer_of_a_value() {
    for file in ["json-test-suite/test_parsing", "json-test-suite/test_transform"]
        .map(|name| below(&committed(name)).unwrap())
        .iter()
        .flatten()
    {
        // A raw value comes from a `&str`, and the others are refused before that.
        let Ok(text) = str::from_utf8(&file.text) else { continue };
        let raw = RawValue::parse(text).map(|raw| Value::parse(raw.as_str()).unwrap().to_string());
        assert_eq!(raw, Value::parse(text).map(|value| value.to_string()), "{}", file.name);
    }
}

#[test]
fn a_transformed_value_comes_out_as_it_was_written() {
    let files = below(&committed("json-test-suite/test_transform")).unwrap();
    let written: Vec<_> = files
        .iter()
        .map(|file| (file.name.as_str(), (SUBJECT.parser.write)(&file.text, Layout::Compact)))
        .collect();
    let expected = TRANSFORMED.map(|(name, text)| (name, text.map(str::to_owned)));
    assert_eq!(written, expected);
}

#[test]
fn every_parser_agrees_with_the_reference() {
    let parsing = Verdicts::of(&below(&committed("json-test-suite/test_parsing")).unwrap());
    let accepted = CHOICES.iter().filter(|(_, answer, _)| *answer).count();
    parsing.assert_counts(ACCEPTED + accepted, REFUSED + CHOICES.len() - accepted);
    let transform = Verdicts::of(&below(&committed("json-test-suite/test_transform")).unwrap());
    transform.assert_counts(16, 6);
}
