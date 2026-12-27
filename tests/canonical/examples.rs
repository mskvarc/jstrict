//! The examples of RFC 8785.

use jstrict::{ArrayRef, Document, NumberBuf, ObjectRef, Value, canonical};

use crate::canonical_text;

/// The sample of sections 3.2.2 and 3.2.3, with the canonical form that section 3.2.3 gives for it. `[333333333.33333329]`
/// is rounded, and the value keeps its text.
#[test]
fn the_sample_has_its_canonical_form() {
    let sample = r#"{
        "numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001],
        "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
        "literals": [null, true, false]
    }"#;
    let expected = concat!(
        r#"{"literals":[null,true,false],"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"#,
        r#""string":"€$\u000f\nA'B\"\\\\\"/"}"#
    );
    let value = Value::parse(sample).unwrap();
    assert_eq!(canonical::to_string(&value).unwrap(), expected);
    let numbers = value.as_object().unwrap().get_last("numbers").unwrap().as_array().unwrap();
    assert_eq!(numbers[0].as_number().unwrap().as_str(), "333333333.33333329");
}

/// The keys of section 3.2.3 and the order that it gives for their values.
#[test]
fn keys_are_sorted_as_in_section_3_2_3() {
    let sample = r#"{
        "\u20ac": "Euro Sign",
        "\r": "Carriage Return",
        "\ufb33": "Hebrew Letter Dalet With Dagesh",
        "1": "One",
        "\ud83d\ude00": "Emoji: Grinning Face",
        "\u0080": "Control",
        "\u00f6": "Latin Small Letter O With Diaeresis"
    }"#;
    let text = canonical_text(sample).unwrap();
    let sorted = Value::parse(&text).unwrap();
    let values: Vec<_> = sorted.as_object().unwrap().values().map(|value| value.as_str().unwrap()).collect();
    assert_eq!(
        values,
        [
            "Carriage Return",
            "One",
            "Control",
            "Latin Small Letter O With Diaeresis",
            "Euro Sign",
            "Emoji: Grinning Face",
            "Hebrew Letter Dalet With Dagesh"
        ]
    );
    assert!(text.starts_with(r#"{"\r":"Carriage Return","1":"#));
}

/// The doubles of appendix B that have a text, by their bits.
#[test]
fn the_numbers_of_appendix_b_have_their_texts() {
    for (bits, expected) in [
        (0x0000_0000_0000_0000, "0"),
        (0x8000_0000_0000_0000, "0"),
        (0x0000_0000_0000_0001, "5e-324"),
        (0x8000_0000_0000_0001, "-5e-324"),
        (0x7fef_ffff_ffff_ffff, "1.7976931348623157e+308"),
        (0xffef_ffff_ffff_ffff, "-1.7976931348623157e+308"),
        (0x4340_0000_0000_0000, "9007199254740992"),
        (0xc340_0000_0000_0000, "-9007199254740992"),
        (0x4430_0000_0000_0000, "295147905179352830000"),
        (0x44b5_2d02_c7e1_4af5, "9.999999999999997e+22"),
        (0x44b5_2d02_c7e1_4af6, "1e+23"),
        (0x44b5_2d02_c7e1_4af7, "1.0000000000000001e+23"),
        (0x444b_1ae4_d6e2_ef4e, "999999999999999700000"),
        (0x444b_1ae4_d6e2_ef4f, "999999999999999900000"),
        (0x444b_1ae4_d6e2_ef50, "1e+21"),
        (0x3eb0_c6f7_a0b5_ed8c, "9.999999999999997e-7"),
        (0x3eb0_c6f7_a0b5_ed8d, "0.000001"),
        (0x41b3_de43_5555_5553, "333333333.3333332"),
        (0x41b3_de43_5555_5554, "333333333.33333325"),
        (0x41b3_de43_5555_5555, "333333333.3333333"),
        (0x41b3_de43_5555_5556, "333333333.3333334"),
        (0x41b3_de43_5555_5557, "333333333.33333343"),
        (0xbecb_f647_612f_3696, "-0.0000033333333333333333"),
        (0x4314_3ff3_c1cb_0959, "1424953923781206.2"),
    ] {
        let number = NumberBuf::try_from(f64::from_bits(bits)).unwrap();
        assert_eq!(canonical_text(number.as_str()).unwrap(), expected, "{bits:016x}");
    }
}

/// Section 3.2.2.3 gives every number the text of the double nearest to it, however it is written.
#[test]
fn a_number_has_the_text_of_the_nearest_double() {
    for (text, expected) in [
        ("-0", "0"),
        ("-0.0e5", "0"),
        ("1.0", "1"),
        ("100E-2", "1"),
        ("999999999999999", "999999999999999"),
        ("-999999999999999", "-999999999999999"),
        ("9007199254740993", "9007199254740992"),
        ("123456789012345678901", "123456789012345680000"),
        ("1000000000000000000000", "1e+21"),
        ("1e-400", "0"),
        ("-1e-400", "0"),
        ("0.1000000000000000055511151231257827", "0.1"),
    ] {
        assert_eq!(canonical_text(text).unwrap(), expected, "{text}");
    }
}

#[test]
fn a_part_of_a_value_has_a_canonical_form_of_its_own() {
    let text = r#"{"b": [{"d": 1, "c": [[], {}, ""]}], "a": 0}"#;
    let (part, whole) = (r#"[{"c":[[],{},""],"d":1}]"#, r#"{"a":0,"b":[{"c":[[],{},""],"d":1}]}"#);
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    let object = value.as_object().unwrap();
    assert_eq!(canonical::to_string(object).unwrap(), whole);
    assert_eq!(canonical::to_string(ObjectRef::try_from(document.root()).unwrap()).unwrap(), whole);
    assert_eq!(canonical::to_string(object.get_last("b").unwrap().as_array().unwrap()).unwrap(), part);
    let items = ArrayRef::try_from(document.root().get_required("b").unwrap()).unwrap();
    assert_eq!(canonical::to_string(items).unwrap(), part);
}
