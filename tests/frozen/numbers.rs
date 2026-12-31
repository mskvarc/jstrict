//! The text of numbers, and the numbers of Rust that they turn into and come from.

use jstrict::{Document, InvalidNumber, Number, NumberBuf, Value};
use std::ptr;

/// The number with this text.
fn number(text: &str) -> NumberBuf {
    text.parse().unwrap()
}

#[test]
fn a_number_is_its_text() {
    for text in [
        "0",
        "-0",
        "1.0",
        "1.50",
        "-12.500E+007",
        "1e999999999999999999999",
        "0.1000000000000000000000000000000000001",
    ] {
        assert_eq!([number(text).as_str(), &number(text).to_string()], [text, text]);
        assert_eq!(Value::parse(text).unwrap().as_number().map(Number::as_str), Some(text));
        assert_eq!(Document::parse(text).unwrap().root().as_number().map(Number::as_str), Some(text));
    }
    for (text, offset) in [
        ("", 0),
        ("-", 1),
        ("+1", 0),
        ("01", 1),
        ("-01", 2),
        (".5", 0),
        ("1.", 2),
        ("1.x", 2),
        ("1e", 2),
        ("1e+", 3),
        ("0x1", 1),
        ("1_0", 1),
        (" 1", 0),
        ("1 ", 1),
        ("NaN", 0),
    ] {
        assert_eq!(
            text.parse::<NumberBuf>().map_err(|error: InvalidNumber| error.offset()).err(),
            Some(offset),
            "{text:?}"
        );
    }
}

#[test]
fn a_number_borrows_a_text_of_any_length() {
    fn borrowed(text: &str) -> Result<&Number, InvalidNumber> {
        Number::parse(text)
    }

    let long = format!("-{digits}.{digits}e-{digits}", digits = "1234567890".repeat(10));
    for text in ["0", "-0", "1.50", "1E+400", &long] {
        let number = borrowed(text).unwrap();
        assert!(ptr::eq(number.as_str(), text), "{text}");
        assert_eq!(number, &text.parse::<NumberBuf>().unwrap(), "{text}");
    }
    for (text, offset) in [
        ("", 0),
        ("-", 1),
        (" 1", 0),
        ("1 ", 1),
        ("+1", 0),
        ("01", 1),
        (".5", 0),
        ("1.", 2),
        ("1e", 2),
        ("1,5", 1),
        ("NaN", 0),
        ("\"1\"", 0),
        ("1é", 1),
    ] {
        assert_eq!(borrowed(text).map_err(|error| error.offset()), Err(offset), "{text}");
        assert_eq!(text.parse::<NumberBuf>().map_err(|error| error.offset()), Err(offset), "{text}");
    }
}

#[test]
fn a_number_has_the_parts_that_it_is_written_with() {
    for (text, minus, integer, fraction, exponent) in [
        ("0", false, "0", None, None),
        ("-0", true, "0", None, None),
        ("120", false, "120", None, None),
        ("1.50", false, "1", Some("50"), None),
        ("0.001", false, "0", Some("001"), None),
        ("1e5", false, "1", None, Some("5")),
        ("-12.500E+007", true, "12", Some("500"), Some("+007")),
        ("1e-999999999999999999999", false, "1", None, Some("-999999999999999999999")),
    ] {
        let number = number(text);
        let parts = number.parts();
        assert_eq!((parts.has_minus(), parts.integer()), (minus, integer), "{text}");
        assert_eq!((parts.fraction(), parts.exponent()), (fraction, exponent), "{text}");
    }
}

#[test]
fn an_integer_type_reads_the_value_and_not_the_spelling() {
    macro_rules! check {
        ($($name:ident)*) => {$(
            let value = |text: &str| $name::try_from(&Value::parse(text).unwrap()).ok();
            for (text, integer) in [("1", 1), ("1.0", 1), ("1e2", 100), ("50E-1", 5), ("0.012e+3", 12), ("-0", 0), ("0e99", 0)] {
                assert_eq!(value(text), Some(integer), "{text}");
                assert_eq!($name::try_from(&*number(text)).ok(), Some(integer), "{text}");
                assert_eq!($name::try_from(&number(text)).ok(), Some(integer), "{text}");
                assert_eq!($name::try_from(number(text)).ok(), Some(integer), "{text}");
                assert_eq!($name::try_from(Value::parse(text).unwrap()).ok(), Some(integer), "{text}");
                assert_eq!($name::try_from(Document::parse(text).unwrap().root()).ok(), Some(integer), "{text}");
            }
            assert_eq!([value(&$name::MIN.to_string()), value(&$name::MAX.to_string())], [Some($name::MIN), Some($name::MAX)]);
            for text in ["1.5", "1e-1", "1e39", "-1e39", &format!("{}0", $name::MAX), &format!("-1{}", $name::MAX)] {
                assert_eq!(value(text), None, "{text}");
            }
        )*};
    }
    check!(i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);
    // The first integers past each range, which is 2^63, 2^64, 2^127 and 2^128.
    assert_eq!(number("9223372036854775807.0").to_i64(), Some(i64::MAX));
    assert_eq!([number("9223372036854775808").to_i64(), number("-9223372036854775809").to_i64()], [None, None]);
    assert_eq!(number("1.8446744073709551615e19").to_u64(), Some(u64::MAX));
    assert_eq!([number("18446744073709551616").to_u64(), number("-1").to_u64()], [None, None]);
    assert_eq!(number("-170141183460469231731687303715884105728").to_i128(), Some(i128::MIN));
    assert_eq!(number("170141183460469231731687303715884105728").to_i128(), None);
    assert_eq!(number("340282366920938463463374607431768211455").to_u128(), Some(u128::MAX));
    assert_eq!(number("340282366920938463463374607431768211456").to_u128(), None);
}

/// 2^60 is 1152921504606846976, and ECMAScript writes the double as 1152921504606847000. The smallest numbers above zero are
/// 2^-1074 and 2^-149, whose shortest texts are `5e-324` and `1e-45`.
#[test]
fn a_float_is_exact_when_its_shortest_text_has_the_value() {
    for (text, float) in [
        ("0.1", Some(0.1)),
        ("0.100", Some(0.1)),
        ("1E2", Some(100.0)),
        ("-0", Some(-0.0)),
        ("9007199254740992", Some(9_007_199_254_740_992.0)),
        ("9007199254740993", None),
        ("0.10000000000000000001", None),
        ("1152921504606846976", None),
        ("1152921504606847000", Some(1_152_921_504_606_846_976.0)),
        ("5e-324", Some(f64::from_bits(1))),
        ("4.94e-324", None),
        ("1.7976931348623157e308", Some(f64::MAX)),
        ("1e400", None),
        ("1e-400", None),
    ] {
        assert_eq!(number(text).to_f64().map(f64::to_bits), float.map(f64::to_bits), "{text}");
    }
    for (text, float) in [
        ("0.1", Some(0.1)),
        ("-0.0", Some(-0.0)),
        ("16777216", Some(16_777_216.0)),
        ("16777217", None),
        ("0.123456789", None),
        ("1e-45", Some(f32::from_bits(1))),
        ("1.4e-45", None),
        ("3.4028235e38", Some(f32::MAX)),
        ("1e39", None),
    ] {
        assert_eq!(number(text).to_f32().map(f32::to_bits), float.map(f32::to_bits), "{text}");
    }
}

/// Above 2^53 every second integer is a double. The largest double and half a step more is 1.797693134862315807937...e308,
/// and half of the smallest one is 2.47032822920623272088...e-324.
#[test]
fn a_rounded_float_is_the_nearest_one() {
    for (text, float) in [
        ("0.10000000000000000001", Some(0.1)),
        ("9007199254740993", Some(9_007_199_254_740_992.0)),
        ("9007199254740993.00000000000000000001", Some(9_007_199_254_740_994.0)),
        ("9007199254740995", Some(9_007_199_254_740_996.0)),
        ("1.7976931348623158e308", Some(f64::MAX)),
        ("1.7976931348623159e308", None),
        ("-1e400", None),
        ("2.4703282292062327e-324", Some(0.0)),
        ("2.4703282292062328e-324", Some(f64::from_bits(1))),
        ("-1e-400", Some(-0.0)),
    ] {
        assert_eq!(number(text).to_f64_rounded().map(f64::to_bits), float.map(f64::to_bits), "{text}");
        let read = f64::try_from(&Value::parse(text).unwrap()).ok();
        assert_eq!(read.map(f64::to_bits), float.map(f64::to_bits), "{text}");
    }
    for (text, float) in [
        // 1 + 2^-24 is between two neighbours. The second number is above it by less than an `f64` can tell.
        ("1.000000059604644775390625", Some(1.0)),
        ("1.00000005960464477539062500000001", Some(1.0 + f32::EPSILON)),
        // 2^128 - 2^103 is as near to the largest `f32` as to 2^128, which is past the range.
        ("340282356779733661637539395458142568447", Some(f32::MAX)),
        ("340282356779733661637539395458142568448", None),
        ("-1e-60", Some(-0.0)),
    ] {
        assert_eq!(number(text).to_f32_rounded().map(f32::to_bits), float.map(f32::to_bits), "{text}");
        let read = f32::try_from(&Value::parse(text).unwrap()).ok();
        assert_eq!(read.map(f32::to_bits), float.map(f32::to_bits), "{text}");
    }
}

#[test]
fn an_integer_becomes_its_digits() {
    let texts = [
        NumberBuf::from(0),
        NumberBuf::from(i8::MIN),
        NumberBuf::from(u8::MAX),
        NumberBuf::from(i16::MIN),
        NumberBuf::from(u16::MAX),
        NumberBuf::from(i32::MIN),
        NumberBuf::from(u32::MAX),
        NumberBuf::from(i64::MIN),
        NumberBuf::from(u64::MAX),
        NumberBuf::from(i128::MIN),
        NumberBuf::from(u128::MAX),
        NumberBuf::from(-7_isize),
        NumberBuf::from(1_000_000_usize),
    ];
    assert_eq!(
        texts.each_ref().map(|number| number.as_str()),
        [
            "0",
            "-128",
            "255",
            "-32768",
            "65535",
            "-2147483648",
            "4294967295",
            "-9223372036854775808",
            "18446744073709551615",
            "-170141183460469231731687303715884105728",
            "340282366920938463463374607431768211455",
            "-7",
            "1000000",
        ]
    );
    assert_eq!(
        texts.each_ref().map(|number| Value::from(number).to_string()),
        texts.each_ref().map(ToString::to_string)
    );
}

/// Most doubles are those of RFC 8785 appendix B, which has the texts of ECMAScript.
#[test]
fn a_float_becomes_the_text_of_ecmascript() {
    for (bits, text) in [
        (0x0000_0000_0000_0000, "0"),
        (0x8000_0000_0000_0000, "-0"),
        (0x3ff0_0000_0000_0000, "1"),
        (0x3ff8_0000_0000_0000, "1.5"),
        (0x0000_0000_0000_0001, "5e-324"),
        (0x7fef_ffff_ffff_ffff, "1.7976931348623157e+308"),
        (0xffef_ffff_ffff_ffff, "-1.7976931348623157e+308"),
        (0x4340_0000_0000_0000, "9007199254740992"),
        (0x4430_0000_0000_0000, "295147905179352830000"),
        (0x44b5_2d02_c7e1_4af6, "1e+23"),
        (0x444b_1ae4_d6e2_ef4f, "999999999999999900000"),
        (0x444b_1ae4_d6e2_ef50, "1e+21"),
        (0x3eb0_c6f7_a0b5_ed8c, "9.999999999999997e-7"),
        (0x3eb0_c6f7_a0b5_ed8d, "0.000001"),
        (0x41b3_de43_5555_5555, "333333333.3333333"),
        (0xbecb_f647_612f_3696, "-0.0000033333333333333333"),
    ] {
        let float = f64::from_bits(bits);
        assert_eq!(NumberBuf::try_from(float).unwrap().as_str(), text);
        assert_eq!(Value::try_from(float).unwrap().to_string(), text);
    }
    for (float, text) in [
        (0.1, "0.1"),
        (-0.0, "-0"),
        (16_777_216.0, "16777216"),
        (1e21, "1e+21"),
        (1e-7, "1e-7"),
        (f32::MAX, "3.4028235e+38"),
        (f32::from_bits(1), "1e-45"),
        // 2^60, for which an `f32` needs fewer digits than an `f64`.
        (1_152_921_504_606_846_976.0, "1152921500000000000"),
    ] {
        let float: f32 = float;
        assert_eq!(NumberBuf::try_from(float).unwrap().as_str(), text);
        assert_eq!(Value::try_from(float).unwrap().to_string(), text);
    }
    for float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(NumberBuf::try_from(float).is_err() && Value::try_from(float).is_err());
    }
    for float in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(NumberBuf::try_from(float).is_err() && Value::try_from(float).is_err());
    }
}
