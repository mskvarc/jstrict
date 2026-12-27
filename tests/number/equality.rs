//! `==` and `Hash` of numbers, by the exact value.

use std::{
    collections::HashSet,
    hash::{BuildHasher, RandomState},
};

use jstrict::{Number, NumberBuf};
use jstrict_oracles::equality::equal_texts;
use proptest::prelude::{Strategy, any, prop_assert, prop_assert_eq, proptest};

use crate::{cases, number, respelled};

/// Numbers with few digits and exponents, so that two of them are often equal.
fn small_numbers() -> impl Strategy<Value = String> {
    "-?(0|[1-3][0-2]{0,2})(\\.[0-2]{1,3})?([eE][-+]?0?[0-3])?"
}

/// Numbers of the whole grammar, with parts of up to 45 digits.
fn any_number() -> impl Strategy<Value = String> {
    "-?(0|[1-9][0-9]{0,45})(\\.[0-9]{1,45})?([eE][-+]?[0-9]{1,45})?"
}

#[test]
fn a_number_is_found_by_its_value() {
    let numbers: HashSet<NumberBuf> = ["1.0", "10", "0.5"].map(number).into();
    for (text, found) in [("1", true), ("1e1", true), ("5e-1", true), ("-1", false), ("0.50000000000000000000001", false)] {
        assert_eq!(numbers.contains(&*number(text) as &Number), found, "{text}");
    }
}

/// RFC 6902 section 4.6: numbers are equal if "their values are numerically equal". A double holds neither of these.
#[test]
fn numbers_that_no_double_tells_apart_are_different() {
    assert_ne!(number("9007199254740992"), number("9007199254740993"));
    assert_ne!(number("0.1"), number("0.1000000000000000055511151231257827"));
    assert_ne!(number("1e400"), number("1e401"));
}

#[test]
fn long_numbers_are_compared_in_one_pass() {
    let zeros = "0".repeat(1_000_000);
    let whole = number(&format!("1{zeros}"));
    assert_eq!(whole, number("1e1000000"));
    assert_eq!(whole, number(&format!("0.{zeros}1e2000001")));
    assert_ne!(whole, number(&format!("1{zeros}.1")));
    let nines = "9".repeat(1_000_000);
    assert_eq!(number(&format!("1e{nines}")), number(&format!("0.1e1{zeros}")));
    assert_ne!(number(&format!("1e{nines}")), number(&format!("1e1{zeros}")));
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn numbers_are_equal_as_the_reference_says(left in small_numbers(), right in small_numbers()) {
        let equal = equal_texts(left.as_bytes(), right.as_bytes());
        let (left, right) = (number(&left), number(&right));
        prop_assert_eq!(Some(left == right), equal, "{} == {}", left, right);
        if left == right {
            let hasher = RandomState::new();
            prop_assert_eq!(hasher.hash_one(&left), hasher.hash_one(&right), "{} and {}", left, right);
        }
    }

    #[test]
    fn the_conversions_of_a_number_agree(text in any_number()) {
        let number = number(&text);
        let integer = number.to_i128();
        prop_assert_eq!(number.to_i64(), integer.and_then(|integer| integer.try_into().ok()));
        prop_assert_eq!(number.to_u64(), integer.and_then(|integer| integer.try_into().ok()));
        if let Some(integer) = integer {
            prop_assert_eq!(&NumberBuf::from(integer), &number);
        }
        for (exact, rounded) in [
            (number.to_f64(), number.to_f64_rounded()),
            (number.to_f32().map(f64::from), number.to_f32_rounded().map(f64::from)),
        ] {
            prop_assert!(exact.is_none() || exact == rounded);
        }
        if let Some(double) = number.to_f64() {
            prop_assert_eq!(&NumberBuf::try_from(double).unwrap(), &number);
        }
    }

    #[test]
    fn a_number_and_its_neighbour_are_equal_as_the_reference_says(text in any_number(), step in -2_i8..=2, zero in any::<bool>()) {
        let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((&text, "0"));
        // The same digits with one zero more, and an exponent that is right for one step only.
        let mantissa = match (zero, mantissa.contains('.')) {
            (true, true) => format!("{mantissa}0"),
            (true, false) => format!("{mantissa}.0"),
            (false, _) => mantissa.to_owned(),
        };
        let exponent = exponent.parse::<i128>().map_or_else(|_| exponent.to_owned(), |exponent| (exponent + i128::from(step)).to_string());
        let neighbour = format!("{mantissa}e{exponent}");
        prop_assert_eq!(Some(number(&text) == number(&neighbour)), equal_texts(text.as_bytes(), neighbour.as_bytes()), "{}", neighbour);
    }

    #[test]
    fn every_spelling_of_a_long_number_is_equal(digits in "[1-9][0-9]{0,60}", negative in any::<bool>(), places in 0_usize..80, zeros in 0_usize..80) {
        let hasher = RandomState::new();
        let plain = number(&respelled(negative, &digits, 0, 0));
        let other = number(&respelled(negative, &digits, places, zeros));
        prop_assert_eq!(hasher.hash_one(&plain), hasher.hash_one(&other));
        prop_assert_eq!(&plain, &other);
        prop_assert!(plain != number(&respelled(!negative, &digits, places, zeros)));
        let longer = [&digits, "1"].concat();
        prop_assert!(plain != number(&respelled(negative, &longer, places, zeros)));
    }
}
