//! The text of a float is that of ECMA-262, reading a number gives the nearest float, and every other conversion, `==` and
//! `Hash` follow the exact value.
#![no_main]

use std::hash::{BuildHasher, RandomState};

use jstrict::NumberBuf;
use jstrict_oracles::{
    equality::equal_texts,
    float_text,
    reference,
    subject::{SUBJECT, every_parser},
};
use libfuzzer_sys::{
    arbitrary::{self, Arbitrary},
    fuzz_target,
};

/// A float to write, or a number to read.
#[derive(Arbitrary, Debug)]
enum Input {
    /// The bits of a double.
    Double(u64),
    /// The bits of a single.
    Single(u32),
    /// A number close to the middle between two doubles.
    Tie {
        /// The double below the middle, before it is shifted.
        mantissa: u64,
        /// The power of two that both doubles are multiplied by.
        shift: u8,
        /// Where the number stands.
        side: Side,
    },
    /// Any number.
    Decimal {
        /// Whether it is below zero.
        negative: bool,
        /// Its digits, each taken modulo 10.
        digits: Vec<u8>,
        /// The digits before the point.
        whole: u8,
        /// Its exponent.
        exponent: Option<i16>,
    },
    /// A number with an exponent of any length, and another one that is often equal to it.
    Pair {
        /// Whether both are below zero.
        negative: bool,
        /// Their digits, each taken modulo 10.
        digits: Vec<u8>,
        /// The digits before the point of the first one.
        whole: u8,
        /// The sign of the exponents.
        sign: Sign,
        /// The digits of the exponent of the first one, each taken modulo 10.
        exponent: Vec<u8>,
        /// How many digits further right the point of the second one is, and how much smaller its exponent.
        moved: u8,
    },
}

/// The sign of an exponent.
#[derive(Arbitrary, Clone, Copy, Debug)]
enum Sign {
    /// The exponent has none.
    None,
    /// It is a `+`.
    Plus,
    /// It is a `-`.
    Minus,
}

/// The place of a number beside the middle of two doubles.
#[derive(Arbitrary, Debug)]
enum Side {
    /// A little below it.
    Below,
    /// Exactly on it.
    Middle,
    /// A little above it.
    Above,
}

fuzz_target!(|input: Input| {
    match input {
        Input::Double(bits) => check_double(f64::from_bits(bits)),
        Input::Single(bits) => check_single(f32::from_bits(bits)),
        Input::Tie { mantissa, shift, side } => check_reading(&near_tie(mantissa, shift, &side)),
        Input::Decimal {
            negative,
            digits,
            whole,
            exponent,
        } => check_reading(&decimal(
            negative,
            &digits,
            whole.into(),
            &exponent.map_or_default(|exponent| exponent.to_string()),
        )),
        Input::Pair {
            negative,
            digits,
            whole,
            sign,
            exponent,
            moved,
        } => {
            let first = decimal(negative, &digits, whole.into(), &signed(sign, &exponent, 0));
            let second = decimal(
                negative,
                &digits,
                usize::from(whole) + usize::from(moved % 10),
                &signed(sign, &exponent, moved % 10),
            );
            check_values(&first, &second);
            check_values(&second, &first);
        }
    }
});

/// jstrict and the steps of the standard give a double the same text, which reads as the same double. JSON has no text
/// for the others.
fn check_double(value: f64) {
    let text = float_text::double(value);
    assert_eq!(text, (SUBJECT.write_double)(value));
    if let Some(text) = text {
        assert_eq!(text.parse(), Ok(value));
        check_reading(&text);
    }
}

/// Like [`check_double`], for a single.
fn check_single(value: f32) {
    let text = float_text::single(value);
    assert_eq!(text, (SUBJECT.write_single)(value));
    if let Some(text) = text {
        assert_eq!(text.parse(), Ok(value));
        check_reading(&text);
    }
}

/// Every parser reads the number, and one that rounds takes the nearest float.
fn check_reading(text: &str) {
    let document = format!("[{text}]");
    let expected = reference::read(document.as_bytes());
    assert!(expected.is_ok(), "{text}");
    for parser in every_parser() {
        assert_eq!(parser.unexplained(document.as_bytes(), &expected), [], "{} on {text}", parser.name);
    }
    let double: Option<f64> = text.parse().ok();
    let single: Option<f32> = text.parse().ok();
    assert_eq!((SUBJECT.read_double)(text), double.filter(|double| double.is_finite()), "{text}");
    assert_eq!((SUBJECT.read_single)(text), single.filter(|single| single.is_finite()), "{text}");
    check_values(text, text);
}

/// The conversions of the first number that do not round have its exact value, and `==` and `Hash` agree with the class
/// equality of the oracles.
fn check_values(text: &str, other: &str) {
    let numbers = (text.parse::<NumberBuf>(), other.parse::<NumberBuf>());
    assert!(numbers.0.is_ok() && numbers.1.is_ok(), "{text} and {other}");
    let (Ok(number), Ok(other)) = numbers else { return };
    let integer = integer(text);
    assert_eq!(number.to_i64(), integer.as_ref().and_then(|integer| integer.parse().ok()), "{text}");
    assert_eq!(number.to_u64(), integer.as_ref().and_then(|integer| integer.parse().ok()), "{text}");
    assert_eq!(number.to_i128(), integer.as_ref().and_then(|integer| integer.parse().ok()), "{text}");
    assert_eq!(number.to_u128(), integer.as_ref().and_then(|integer| integer.parse().ok()), "{text}");
    let is_named = |float: Option<String>| float.and_then(|float| equal_texts(float.as_bytes(), text.as_bytes())) == Some(true);
    assert_eq!(
        number.to_f64(),
        number.to_f64_rounded().filter(|double| is_named(float_text::double(*double))),
        "{text}"
    );
    assert_eq!(
        number.to_f32(),
        number.to_f32_rounded().filter(|single| is_named(float_text::single(*single))),
        "{text}"
    );
    let equal = number == other;
    assert_eq!(Some(equal), equal_texts(text.as_bytes(), other.as_str().as_bytes()), "{text} == {other}");
    let hasher = RandomState::new();
    assert!(
        !equal || hasher.hash_one(&number) == hasher.hash_one(&other),
        "the hashes of {text} and {other}"
    );
}

/// The digits of a number that is an integer of up to 40 digits, with its sign unless it is zero.
fn integer(text: &str) -> Option<String> {
    let (sign, unsigned) = text.strip_prefix('-').map_or(("", text), |unsigned| ("-", unsigned));
    let (mantissa, exponent) = unsigned.split_once('e').unwrap_or((unsigned, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = [whole, fraction].concat();
    let significant = digits.trim_end_matches('0');
    if significant.is_empty() {
        return Some("0".to_owned());
    }
    // An exponent that is too long for an `i128` leaves no integer of 40 digits, because the text is far shorter.
    let zeros = exponent.parse::<i128>().ok()? - i128::try_from(fraction.len()).ok()? + i128::try_from(digits.len() - significant.len()).ok()?;
    let zeros = usize::try_from(zeros).ok().filter(|zeros| *zeros <= 40)?;
    let integer = significant.trim_start_matches('0');
    (integer.len() + zeros <= 40).then(|| format!("{sign}{integer}{}", "0".repeat(zeros)))
}

/// A number near `(2 * mantissa + 1) * 2^shift`, which is the middle between two doubles.
fn near_tie(mantissa: u64, shift: u8, side: &Side) -> String {
    let mantissa = u128::from(mantissa >> 11 | 1 << 52);
    let middle = (2 * mantissa + 1) << (shift % 70);
    match side {
        Side::Below => format!("{}.999999999999999999999999999", middle - 1),
        Side::Middle => middle.to_string(),
        Side::Above => format!("{middle}.000000000000000000000000001"),
    }
}

/// The text of a number with these parts.
fn decimal(negative: bool, digits: &[u8], whole: usize, exponent: &str) -> String {
    let digits: String = digits.iter().map(|digit| char::from(b'0' + digit % 10)).collect();
    let digits = format!("{digits:0<whole$}");
    let (whole, fraction) = digits.split_at_checked(whole).unwrap_or((&digits, ""));
    let whole = whole.trim_start_matches('0');
    let sign = if negative { "-" } else { "" };
    let whole = if whole.is_empty() { "0" } else { whole };
    let point = if fraction.is_empty() { "" } else { "." };
    let mark = if exponent.is_empty() { "" } else { "e" };
    format!("{sign}{whole}{point}{fraction}{mark}{exponent}")
}

/// The text of an exponent with these digits, after its value has gone down by `less`. That is exact where the last digit
/// has room for it. Elsewhere it is another exponent.
fn signed(sign: Sign, digits: &[u8], less: u8) -> String {
    let (last, before) = digits.split_last().unwrap_or((&0, &[]));
    let (sign, last) = match sign {
        Sign::None => ("", (last % 10).saturating_sub(less)),
        Sign::Plus => ("+", (last % 10).saturating_sub(less)),
        Sign::Minus => ("-", (last % 10 + less).min(9)),
    };
    let before: String = before.iter().map(|digit| char::from(b'0' + digit % 10)).collect();
    format!("{sign}{before}{last}")
}
