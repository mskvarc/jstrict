//! The text of a float against ryu-js, which writes `Number::toString` of ECMA-262.

use jstrict::{NumberBuf, Value};
use proptest::prelude::{any, prop_assert_eq, proptest};

use crate::cases;

/// How far apart the bit patterns are of the singles that a test visits. A debug build visits fewer.
const STEP: usize = if cfg!(debug_assertions) { 9_973 } else { 97 };

/// How many random doubles a test visits. A debug build visits fewer.
const DOUBLES: u64 = if cfg!(debug_assertions) { 100_000 } else { 10_000_000 };

/// The text of ryu-js, with the sign of negative zero that ECMAScript leaves out.
fn expected<F: ryu_js::Float + PartialEq + From<i8>>(float: F, is_negative: bool) -> String {
    if float == F::from(0) && is_negative {
        return "-0".to_owned();
    }
    ryu_js::Buffer::new().format_finite(float).to_owned()
}

/// Checks the text of a double and what it reads as.
fn check_double(double: f64) {
    let number = NumberBuf::try_from(double).unwrap();
    assert_eq!(number.as_str(), expected(double, double.is_sign_negative()), "{:016x}", double.to_bits());
    let read = [number.to_f64(), number.to_f64_rounded()].map(|read| read.map(f64::to_bits));
    assert_eq!(read, [Some(double.to_bits()); 2], "{number}");
}

/// Checks the text of a single and what it reads as.
fn check_single(single: f32) {
    let number = NumberBuf::try_from(single).unwrap();
    assert_eq!(number.as_str(), expected(single, single.is_sign_negative()), "{:08x}", single.to_bits());
    let read = [number.to_f32(), number.to_f32_rounded()].map(|read| read.map(f32::to_bits));
    assert_eq!(read, [Some(single.to_bits()); 2], "{number}");
}

#[test]
fn negative_zero_keeps_its_sign_and_equals_zero() {
    for zero in [NumberBuf::try_from(-0.0_f64), NumberBuf::try_from(-0.0_f32)] {
        let zero = zero.unwrap();
        assert_eq!(zero.as_str(), "-0");
        assert_eq!(zero, NumberBuf::from(0));
    }
    let value = Value::try_from(-0.0).unwrap();
    assert_eq!(value.as_number().map(ToString::to_string).as_deref(), Some("-0"));
}

#[test]
fn every_power_of_two_and_of_ten_has_the_text_of_the_standard() {
    for exponent in 0..2047 {
        let power = f64::from_bits(exponent << 52);
        for double in [power, power.next_up(), power.next_down(), -power] {
            check_double(double);
        }
    }
    for exponent in 0..255 {
        let power = f32::from_bits(exponent << 23);
        for single in [power, power.next_up(), power.next_down(), -power] {
            check_single(single);
        }
    }
    for exponent in -330..309 {
        let power: f64 = format!("1e{exponent}").parse().unwrap();
        for double in [power, power.next_up(), power.next_down(), power * 1.5] {
            check_double(double);
        }
        let power: f32 = format!("1e{exponent}").parse().unwrap();
        for single in [power, power.next_up(), power.next_down()].into_iter().filter(|single| single.is_finite()) {
            check_single(single);
        }
    }
}

#[test]
fn singles_from_the_whole_range_have_the_text_of_the_standard() {
    (0..=u32::MAX)
        .step_by(STEP)
        .map(f32::from_bits)
        .filter(|single| single.is_finite())
        .for_each(check_single);
}

/// Half of them have any bits. The others are between 1e-7 and 1e18, where the layout changes and most floats of a program are.
#[test]
fn doubles_from_the_whole_range_and_from_the_usual_one_have_the_text_of_the_standard() {
    let mut bits = 0_u64;
    for _ in 0..DOUBLES / 2 {
        // The steps of SplitMix64, by Steele, Lea and Flood.
        bits = bits.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (bits ^ bits >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        let mixed = mixed ^ mixed >> 31;
        let usual = 1023 - 24 + (mixed >> 52) % 84;
        for double in [mixed, mixed & !(0x7ff << 52) | usual << 52].map(f64::from_bits) {
            if double.is_finite() {
                check_double(double);
            }
        }
    }
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn a_double_has_the_text_of_the_standard_and_comes_back(bits in any::<u64>()) {
        let double = f64::from_bits(bits);
        if double.is_finite() {
            check_double(double);
        } else {
            prop_assert_eq!(NumberBuf::try_from(double).ok(), None);
        }
    }

    #[test]
    fn a_double_with_few_digits_has_the_text_of_the_standard(digits in any::<u64>(), kept in 1_usize..18, exponent in -40_i32..30) {
        let digits = digits.to_string();
        check_double(format!("{}e{exponent}", digits.get(..kept).unwrap_or(&digits)).parse().unwrap());
    }
}
