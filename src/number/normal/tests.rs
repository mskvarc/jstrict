//! Which spellings have one value.

use crate::number::{Number, normal::Normal};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::hash::{Hash, Hasher};

/// A hasher that keeps every call, so that two numbers have equal hashes under every hasher only if the calls agree.
#[derive(Default)]
struct Calls(Vec<Vec<u8>>);

impl Hasher for Calls {
    fn finish(&self) -> u64 {
        0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0.push(bytes.to_vec());
    }
}

/// What a number gives a hasher.
fn hashed(number: &Normal<'_>) -> Vec<Vec<u8>> {
    let mut calls = Calls::default();
    number.hash(&mut calls);
    calls.0
}

/// Checks that numbers are equal and hash alike if they are in one group, and neither if they are not.
fn assert_groups<T: AsRef<str>>(groups: &[Vec<T>]) {
    let texts = groups
        .iter()
        .enumerate()
        .flat_map(|(group, texts)| texts.iter().map(move |text| (group, text.as_ref())));
    let numbers: Vec<_> = texts
        .map(|(group, text)| {
            let number = Normal::of(Number::from_text(text));
            let hash = hashed(&number);
            (group, text, number, hash)
        })
        .collect();
    for (left_group, left_text, left, left_hash) in &numbers {
        for (right_group, right_text, right, right_hash) in &numbers {
            let equal = left_group == right_group;
            assert_eq!(left == right, equal, "{left_text} == {right_text}");
            assert_eq!(left_hash == right_hash, equal, "the hashes of {left_text} and {right_text}");
        }
    }
}

#[test]
fn every_spelling_of_a_value_is_equal_and_no_other_one() {
    assert_groups(&[
        ["0", "-0", "0.000", "0e5", "-0.0E-7"].to_vec(),
        ["1", "1.0", "1e0", "10e-1", "0.1e1", "0.01E+2", "1.000e00", "100e-0002"].to_vec(),
        ["-1", "-1.0", "-10E-1"].to_vec(),
        ["10", "1e1", "10.0", "0.1e2"].to_vec(),
        ["0.1", "1e-1", "0.10", "10.0e-2"].to_vec(),
        ["-12.5", "-125e-1", "-0.125e2", "-12.50"].to_vec(),
        ["1200", "12e2", "1.2e3", "0.0012e6"].to_vec(),
        ["12", "0.12e2"].to_vec(),
        ["102", "1.02e2"].to_vec(),
        ["1.2", "12e-1"].to_vec(),
        ["11"].to_vec(),
        ["21"].to_vec(),
        ["22"].to_vec(),
        ["1.01"].to_vec(),
    ]);
}

#[test]
fn no_digit_of_a_long_number_is_ignored() {
    // 45 digits, so that a hasher gets three groups of them.
    let digits = "123456789012345678901234567890123456789012345";
    let mut spellings: Vec<String> = [1, 2, 18, 19, 20, 38, 44]
        .into_iter()
        .map(|point| {
            let (whole, fraction) = digits.split_at_checked(point).unwrap_or_default();
            format!("{whole}.{fraction}e{exponent}", exponent = digits.len() - point)
        })
        .collect();
    spellings.push(digits.to_string());
    spellings.push(format!("{digits}000e-3"));
    let another = |last: char| [digits.trim_end_matches('5'), &last.to_string()].concat();
    assert_groups(&[
        spellings,
        [another('4')].to_vec(),
        [another('6')].to_vec(),
        [format!("{digits}0")].to_vec(),
        [format!("{digits}.00000000000000000000000000000000000000000001")].to_vec(),
    ]);
}

/// The first 19 digits are one group, and the second groups are `01` and `1`.
#[test]
fn a_zero_at_the_start_of_a_group_of_digits_counts() {
    assert_groups(&[["1111111111111111111.01"].to_vec(), ["1111111111111111111.1"].to_vec()]);
}

#[test]
fn an_exponent_that_fits_no_integer_type_is_exact() {
    // 10^41 and the numbers around it.
    let nines = "99999999999999999999999999999999999999999";
    let eight = "99999999999999999999999999999999999999998";
    let seven = "99999999999999999999999999999999999999997";
    let power = "100000000000000000000000000000000000000000";
    let one = "100000000000000000000000000000000000000001";
    assert_groups(&[
        [
            format!("1e{nines}"),
            format!("10e{eight}"),
            format!("100.0E+{seven}"),
            format!("0.1e{power}"),
            format!("0.010e000{one}"),
        ]
        .to_vec(),
        [format!("1e{eight}"), format!("0.1e{nines}"), format!("10e{seven}")].to_vec(),
        [format!("1e{power}"), format!("10e{nines}"), format!("0.1e{one}")].to_vec(),
        [format!("-1e{nines}"), format!("-0.1e{power}")].to_vec(),
        [format!("2e{nines}")].to_vec(),
        [format!("1e-{nines}"), format!("10e-{power}"), format!("0.1e-{eight}"), format!("100e-{one}")].to_vec(),
        [format!("1e-{eight}"), format!("10e-{nines}"), format!("0.1e-{seven}")].to_vec(),
        [format!("1e-{power}"), format!("10e-{one}"), format!("0.1e-{nines}")].to_vec(),
        ["0".to_string(), format!("0e{nines}"), format!("-0.0e-{nines}")].to_vec(),
    ]);
}

#[test]
fn an_exponent_at_the_end_of_an_integer_type_is_exact() {
    let ends = [i32::MIN.into(), i32::MAX.into(), i64::MIN.into(), i64::MAX.into()];
    let exponents = ends.iter().flat_map(|end: &i128| (-1..=1).map(move |step| end + step));
    let groups: Vec<Vec<String>> = exponents
        .map(|exponent| {
            let spelled = |mantissa: &str, zeros: i128| format!("{mantissa}e{}", exponent - zeros);
            [spelled("7", 0), spelled("7000", 3), spelled("0.007", -3)].to_vec()
        })
        .collect();
    assert_groups(&groups);
}
