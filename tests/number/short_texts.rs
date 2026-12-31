//! Every short text of the characters that numbers are made of.

use jstrict::{InvalidNumber, NumberBuf};
use jstrict_oracles::reference;

use crate::parts::joined;

/// The digits that the grammar and the rounding tell apart, and everything else that a number can have.
const BYTES: [u8; 9] = *b"0159-+.eE";

/// The length of the longest texts. There are 66,430 texts of up to 5 bytes, and 5,380,840 of up to 7.
const LONGEST: usize = if cfg!(debug_assertions) { 5 } else { 7 };

/// The integer that a number of so few digits is, as its shortest text. The standard library reads the number.
///
/// A text of 7 bytes has at most 4 digits in front of an exponent of two digits, so a double holds the exact value of each
/// integer of up to 21 digits. A fraction of so few digits stays one, except that a very small one becomes zero.
fn integer(text: &str) -> Option<String> {
    let double: f64 = text.parse().unwrap();
    let mantissa = text.split(['e', 'E']).next().unwrap_or_default();
    let is_zero = !mantissa.contains(['1', '5', '9']);
    let is_integer = double.is_finite() && double.fract() == 0.0 && is_zero == (double == 0.0);
    // Adding zero takes the sign off a zero. `Display` writes every digit of a double and no exponent.
    is_integer.then(|| (double + 0.0).to_string())
}

/// Checks a text against the grammar, and the number that it is against the standard library.
fn check(text: &str) {
    let expected = reference::read(text.as_bytes());
    let found = text.parse::<NumberBuf>();
    assert_eq!(
        found.as_ref().err().map(InvalidNumber::offset),
        expected.err().map(|fault| fault.offset),
        "{text:?}"
    );
    let Ok(number) = found else { return };
    assert_eq!((number.as_str(), number.to_string()), (text, text.to_owned()));
    assert_eq!(joined(&number), text.replace('E', "e"));
    assert_eq!(number.to_f64_rounded(), text.parse().ok().filter(|double: &f64| double.is_finite()), "{text}");
    assert_eq!(number.to_f32_rounded(), text.parse().ok().filter(|single: &f32| single.is_finite()), "{text}");
    let digits = integer(text).unwrap_or_default();
    // The digits of a double are those of the number only so far.
    if digits.len() <= 21 {
        assert_eq!(number.to_i64(), digits.parse().ok(), "{text}");
        assert_eq!(number.to_u64(), digits.parse().ok(), "{text}");
        assert_eq!(number.to_i128(), digits.parse().ok(), "{text}");
        assert_eq!(number.to_u128(), digits.parse().ok(), "{text}");
    }
}

#[test]
fn every_short_text_is_the_number_that_the_grammar_and_the_standard_library_say() {
    let mut texts = vec![String::new()];
    for length in 0..=LONGEST {
        for text in &texts {
            check(text);
        }
        if length < LONGEST {
            texts = texts.iter().flat_map(|text| BYTES.map(|byte| format!("{text}{}", char::from(byte)))).collect();
        }
    }
}
