//! Floats out of numbers: the nearest one, and the one that stands for the number.

use jstrict_oracles::{equality::equal_texts, float_text};
use proptest::prelude::{any, prop_assert_eq, proptest};

use crate::{cases, number};

/// The nearest double.
fn nearest(text: &str) -> Option<f64> {
    number(text).to_f64_rounded()
}

/// So many zeros that the standard library cuts off the exponent that balances them: it reads `1000001` as `100000`.
fn many_zeros() -> String {
    "0".repeat(1_000_000)
}

#[test]
fn a_double_stands_for_the_number_that_its_shortest_text_names() {
    for (text, double) in [
        ("0", 0.0),
        ("0e999999999", 0.0),
        ("10.50", 10.5),
        ("0.1", 0.1),
        ("-0.1000", -0.1),
        ("1e30", 1e30),
        ("1000000000000000000000000000000", 1e30),
        ("123456789012345", 123_456_789_012_345.0),
        ("0.30000000000000004", 0.300_000_000_000_000_04),
        ("9007199254740992", 9_007_199_254_740_992.0),
        ("72057594037927940", 72_057_594_037_927_936.0),
        ("5e-324", 5e-324),
        ("2.2250738585072014e-308", f64::MIN_POSITIVE),
        ("1.7976931348623157e308", f64::MAX),
    ] {
        assert_eq!(number(text).to_f64(), Some(double), "{text}");
        assert_eq!(f64::try_from(&*number(text)), Ok(double), "{text}");
    }
    for text in [
        "0.1000000000000000055",
        "1.00000000000000000001",
        "9007199254740993",
        "72057594037927936",
        "1152921504606846976",
        "-9223372036854775808",
        "3.141592653589793238462643383279",
        // The nearest doubles are 5e-324, 5e-324, 1e-323 and 0.
        "4e-324",
        "4.9406564584124654e-324",
        "1.2e-323",
        "1e-400",
        "1e400",
        "-1e999999999999999999999999999",
    ] {
        assert_eq!(number(text).to_f64(), None, "{text}");
    }
}

#[test]
fn a_single_stands_for_the_number_that_its_shortest_text_names() {
    for (text, single) in [
        ("0.10", 0.1),
        ("16777216", 16_777_216.0),
        ("1e-45", 1e-45),
        ("3.4028235e38", f32::MAX),
        ("0.12345679", 0.123_456_79),
    ] {
        assert_eq!(number(text).to_f32(), Some(single), "{text}");
        assert_eq!(f32::try_from(&*number(text)), Ok(single), "{text}");
    }
    for text in ["0.123456789", "16777217", "134217728", "1.4e-45", "1e-60", "1e39"] {
        assert_eq!(number(text).to_f32(), None, "{text}");
    }
}

#[test]
fn a_negative_zero_keeps_its_sign() {
    for text in ["-0", "-0.0", "-0e5", &format!("-0.{}", many_zeros())] {
        let floats = (number(text).to_f64(), number(text).to_f32());
        assert_eq!(floats, (Some(0.0), Some(0.0)));
        assert!(floats.0.is_some_and(f64::is_sign_negative) && floats.1.is_some_and(f32::is_sign_negative));
    }
    for text in ["-1e-400", &format!("-0.{}1", many_zeros())] {
        assert!(nearest(text).is_some_and(|zero| zero == 0.0 && zero.is_sign_negative()));
    }
}

#[test]
fn a_number_past_the_range_has_no_float() {
    let nines = "9".repeat(100_000);
    for text in [
        "1e309",
        "-1e309",
        "1.7976931348623159e308",
        &format!("1{}", many_zeros()),
        &format!("1e{nines}"),
    ] {
        assert_eq!((nearest(text), number(text).to_f32_rounded()), (None, None));
        assert!(f64::try_from(&*number(text)).is_err() && f32::try_from(&*number(text)).is_err());
    }
    // The middle between the largest single and the next one there would be, which rounds up, and the number below it.
    assert_eq!(number("340282356779733661637539395458142568448").to_f32_rounded(), None);
    assert_eq!(number("340282356779733661637539395458142568447").to_f32_rounded(), Some(f32::MAX));
    assert_eq!(nearest(&format!("1e-{nines}")), Some(0.0));
}

/// 2^24 + 1 lies in the middle of two singles. A little above it the upper one is the nearest, and a double cannot tell
/// the two numbers apart.
#[test]
fn a_single_is_rounded_once() {
    assert_eq!(number("16777217").to_f32_rounded(), Some(16_777_216.0));
    assert_eq!(number("16777217.000000000000000001").to_f32_rounded(), Some(16_777_218.0));
}

#[test]
fn a_long_exponent_and_as_many_digits_balance() {
    let zeros = many_zeros();
    let length = zeros.len();
    for (text, double) in [
        (format!("1{zeros}e-{length}"), 1.0),
        (format!("-25{zeros}e-{length}"), -25.0),
        (format!("0.{zeros}1e{}", length + 1), 1.0),
        (format!("0.{zeros}15e{}", length + 1), 1.5),
        (format!("0.{zeros}1e{}", length - 299), 1e-300),
        (format!("1{zeros}e-{}", length - 300), 1e300),
    ] {
        assert_eq!((nearest(&text), number(&text).to_f64()), (Some(double), Some(double)));
    }
    assert_eq!(nearest(&format!("1{zeros}e-{}", length - 309)), None);
    assert_eq!(nearest(&format!("0.{zeros}1e{}", length - 399)), Some(0.0));
}

/// Texts around the length from which on they get another spelling, and around the exponent 655,360, the first one that the
/// standard library reads as another number.
#[test]
fn a_balanced_text_of_any_length_is_read_exactly() {
    for length in [32_767, 32_768, 32_769, 655_358, 655_359, 655_360, 655_361] {
        // `0.` and `1e` stand around the zeros, and then the exponent with its five or six digits.
        for zeros in [length, length - 4 - length.to_string().len()] {
            let digits = "0".repeat(zeros);
            for text in [format!("0.{digits}1e{}", zeros + 1), format!("1{digits}e-{zeros}")] {
                let floats = (nearest(&text), number(&text).to_f64(), number(&text).to_f32());
                assert_eq!(floats, (Some(1.0), Some(1.0), Some(1.0)), "{zeros} zeros");
            }
        }
    }
}

/// 2^53 + 1 lies in the middle of two doubles.
#[test]
fn a_digit_far_behind_decides_a_tie() {
    let zeros = many_zeros();
    assert_eq!(nearest(&format!("9007199254740993.{zeros}")), Some(9_007_199_254_740_992.0));
    assert_eq!(nearest(&format!("9007199254740993.{zeros}1")), Some(9_007_199_254_740_994.0));
}

/// The exponents at which one integer type after the other ends.
#[test]
fn an_exponent_of_any_size_is_a_zero_or_past_the_range() {
    for exponent in ["400", "32768", "2147483647", "2147483648", "9223372036854775807", "9223372036854775808"] {
        assert_eq!(nearest(&format!("1.5e{exponent}")), None);
        assert_eq!(nearest(&format!("1.5e-{exponent}")), Some(0.0));
        assert_eq!(nearest(&format!("0.{}e{exponent}", "0".repeat(30))), Some(0.0));
    }
}

/// The digits of a number are taken in groups, so this goes through all their numbers before and after the point, with
/// digits that are all nines and with others.
#[test]
fn every_number_of_digits_is_read_as_the_standard_library_reads_it() {
    for digits in ["9172836450918273645546372819", "9999999999999999999999999999", "1000000000000000000000000000"] {
        for whole in 1..=24 {
            for fraction in 0..=24 {
                let whole = if whole == 1 { "0" } else { digits.get(..whole - 1).unwrap() };
                for exponent in ["", "e0", "E+3", "e-9", "e-300", "e290"] {
                    let point = if fraction == 0 { "" } else { "." };
                    let text = format!("{whole}{point}{}{exponent}", digits.get(..fraction).unwrap());
                    for text in [format!("-{text}"), text] {
                        let floats = (number(&text).to_f64_rounded(), number(&text).to_f32_rounded());
                        let expected = (text.parse().ok(), text.parse().ok());
                        assert_eq!(
                            floats,
                            (
                                expected.0.filter(|float: &f64| float.is_finite()),
                                expected.1.filter(|float: &f32| float.is_finite())
                            ),
                            "{text}"
                        );
                    }
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(cases())]

    /// Every double from the smallest to the largest, with fewer digits than it needs, with all of them, and with more.
    #[test]
    fn a_double_with_any_number_of_digits_is_read_as_the_standard_library_reads_it(bits in any::<u64>(), digits in 0_usize..25) {
        let double = f64::from_bits(bits);
        if double.is_finite() {
            for text in [format!("{double:.digits$e}"), format!("{double:e}")] {
                // With few digits, a double close to the largest one is rounded up past the range.
                let expected = text.parse().ok().filter(|double: &f64| double.is_finite());
                prop_assert_eq!(nearest(&text), expected, "{}", text);
                let single = text.parse().ok().filter(|single: &f32| single.is_finite());
                prop_assert_eq!(number(&text).to_f32_rounded(), single, "{}", text);
            }
        }
    }

    /// The middle between two doubles is `(2 * mantissa + 1) * 2^shift`, and both follow from it.
    #[test]
    fn a_number_near_a_tie_goes_to_the_right_side(bits in any::<u64>(), shift in 0_u32..70) {
        let mantissa = u128::from(bits >> 11 | 1 << 52);
        let middle = (2 * mantissa + 1) << shift;
        let double = |mantissa: u128| format!("{}", mantissa << (shift + 1)).parse::<f64>().ok();
        let even = if mantissa.is_multiple_of(2) { mantissa } else { mantissa + 1 };
        prop_assert_eq!(nearest(&format!("{middle}")), double(even));
        prop_assert_eq!(nearest(&format!("{middle}.0000000000000000000000000001")), double(mantissa + 1));
        prop_assert_eq!(nearest(&format!("{}.9999999999999999999999999999", middle - 1)), double(mantissa));
    }

    /// The text of the standard and the equality of the oracles say which double stands for a number. Half of the numbers
    /// have no more digits than every double can tell apart, and many are among the smallest ones, where fewer can be.
    #[test]
    fn a_double_is_exact_when_its_text_equals_the_number(digits in any::<u64>(), kept in 1_usize..20, exponent in -345_i32..310) {
        let digits = digits.to_string();
        let text = format!("{}e{exponent}", digits.get(..kept).unwrap_or(&digits));
        let expected = nearest(&text).filter(|double| {
            equal_texts(float_text::double(*double).unwrap().as_bytes(), text.as_bytes()).unwrap()
        });
        prop_assert_eq!(number(&text).to_f64(), expected, "{}", text);
    }

    /// Like the property of doubles.
    #[test]
    fn a_single_is_exact_when_its_text_equals_the_number(digits in any::<u32>(), kept in 1_usize..11, exponent in -55_i32..40) {
        let digits = digits.to_string();
        let text = format!("{}e{exponent}", digits.get(..kept).unwrap_or(&digits));
        let expected = number(&text).to_f32_rounded().filter(|single| {
            equal_texts(float_text::single(*single).unwrap().as_bytes(), text.as_bytes()).unwrap()
        });
        prop_assert_eq!(number(&text).to_f32(), expected, "{}", text);
    }
}
