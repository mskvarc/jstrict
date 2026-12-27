//! The examples of RFC 8785.

use super::canonical;
use crate::reference::read;

/// The canonical form of a text.
fn canonical_text(text: &str) -> Option<String> {
    canonical(&read(text.as_bytes()).unwrap().events)
}

#[test]
fn the_sample_of_section_3_2_2_has_its_canonical_form() {
    let sample = r#"{
        "numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001],
        "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
        "literals": [null, true, false]
    }"#;
    let expected = concat!(
        r#"{"literals":[null,true,false],"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"#,
        r#""string":"€$\u000f\nA'B\"\\\\\"/"}"#
    );
    assert_eq!(canonical_text(sample).as_deref(), Some(expected));
}

#[test]
fn keys_are_sorted_by_their_utf_16_code_units() {
    // U+1F600 starts with the unit D83D, which is less than FB33.
    let text = "{\"\u{fb33}\":[{\"b\":{},\"a\":[]}],\"\u{1f600}\":2,\"\":3}";
    assert_eq!(canonical_text(text).unwrap(), "{\"\":3,\"\u{1f600}\":2,\"\u{fb33}\":[{\"a\":[],\"b\":{}}]}");
}

#[test]
fn a_duplicate_key_and_a_number_past_the_range_have_no_canonical_form() {
    for text in [r#"{"a":1,"a":1}"#, r#"[{"b":{"a":1,"c":0,"\u0061":2}}]"#, "1e400", r#"{"a":[-1e400]}"#] {
        assert_eq!(canonical_text(text), None, "{text}");
    }
    assert_eq!(canonical_text("[-0,1e-400,-1e-400]").as_deref(), Some("[0,0,0]"));
}
