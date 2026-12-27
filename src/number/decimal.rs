//! A number as an integer times a power of ten.
//!
//! A [`Number`] is known to follow the grammar, so its digits can be taken from both ends of the text, eight at a time
//! and without a loop. [`Decimal::of_short`] does that for up to seven digits, a point and up to 16 more digits, which is
//! what most numbers look like. [`Decimal::of_any`] goes through a number byte by byte.

#![expect(
    clippy::inline_always,
    reason = "a decimal has to stay in registers, and most of its time would go into a call that returns it"
)]

use crate::{
    number::{
        Number,
        nearest::{Binary, nearest},
        normal::Sign,
    },
    scan::digits::{Head, Tail, short_word},
};

/// Any integer with this many digits fits into 64 bits.
const DIGITS: usize = 19;

/// How many digits the last two words of a number have.
const TAIL: usize = 16;

/// The powers of ten that make room for a tail.
const POWERS: [u64; TAIL + 1] = {
    let mut powers = [1; TAIL + 1];
    let mut power = 1;
    let mut rest: &mut [u64] = &mut powers;
    while let Some((slot, higher)) = rest.split_first_mut() {
        *slot = power;
        power *= 10;
        rest = higher;
    }
    powers
};

/// The number `significand * 10^exponent` with a sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decimal {
    /// The sign, also for zero.
    sign: Sign,
    /// The digits without the point.
    significand: u64,
    /// The power of ten.
    exponent: i64,
}

impl Decimal {
    /// Returns `number`, or `None` if it has too many digits for this.
    #[inline(always)]
    pub(super) fn of_short(number: &Number) -> Option<Decimal> {
        let text = number.as_str().as_bytes();
        match Decimal::without_exponent(text) {
            Some(decimal) => Some(decimal),
            None => Decimal::with_exponent(text),
        }
    }

    /// Returns the number `text`, or `None` if it has an exponent or too many digits.
    #[inline(always)]
    fn without_exponent(text: &[u8]) -> Option<Decimal> {
        let (sign, minus) = if text.first() == Some(&b'-') { (Sign::Minus, 1) } else { (Sign::Plus, 0) };
        let (head, middle, last) = words(text);
        // Together, these words have every byte of a number with so few digits.
        let has_letter = Tail(head | middle.0 | last.0).has_letter();
        let head = Head::new(head >> (8 * minus));
        let whole = head.whole();
        let fraction = (text.len() - minus - whole).saturating_sub(1);
        // A single zero before the point doesn't count as a digit. Without the last byte of the word, it isn't known whether
        // the digits before the point go on.
        if whole + minus > 7 || whole + fraction > DIGITS + usize::from(head.starts_with_zero()) || has_letter {
            return None;
        }
        // The first word has room for seven digits with the point between them, or for six if it has lost a byte to the
        // sign. What it can't hold comes from the end of the text. Most lists have numbers of one length, so the CPU knows
        // in advance which of the three it will be.
        let significand = if whole + fraction + minus <= 7 {
            head.integer(fraction)
        } else if whole + fraction + minus <= 15 {
            let in_last = fraction.min(8);
            head.integer(fraction - in_last) * POWERS.get(in_last)? + last.integer(in_last)
        } else {
            let in_tail = fraction.min(TAIL);
            head.integer(fraction - in_tail) * POWERS.get(in_tail)? + middle.integer(in_tail - 8) * 100_000_000 + last.integer(8)
        };
        Some(Decimal {
            sign,
            significand,
            exponent: -i64::from(u8::try_from(fraction).ok()?),
        })
    }

    /// Returns the number `text`, or `None` if it has no exponent, more than seven bytes of one or too many digits.
    #[inline(never)]
    fn with_exponent(text: &[u8]) -> Option<Decimal> {
        let (_, _, last) = words(text);
        let (digits, written) = text.split_at_checked(text.len().checked_sub(8 - last.first_letter())?)?;
        let written = str::from_utf8(written.get(1..)?).ok()?.parse::<i32>().ok()?;
        let decimal = Decimal::without_exponent(digits)?;
        let exponent = decimal.exponent + i64::from(written);
        Some(Decimal { exponent, ..decimal })
    }

    /// Returns `number` with only its first 19 significant digits, and whether there are others that aren't zero. Returns
    /// `None` if the exponent has too many digits.
    pub(super) fn of_any(number: &Number) -> Option<(Decimal, Digits)> {
        let (sign, unsigned) = Sign::split(number.as_str());
        let (digits, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        let (mut significand, mut count, mut left_out) = (0, 0, Digits::All);
        let mut exponent = i64::from(exponent.parse::<i32>().ok()?);
        let mut behind_the_point = 0;
        for byte in digits.bytes() {
            if byte == b'.' {
                behind_the_point = 1;
            } else if count < DIGITS {
                significand = significand * 10 + u64::from(byte - b'0');
                count += usize::from(significand != 0);
                exponent -= behind_the_point;
            } else {
                exponent += 1 - behind_the_point;
                if byte != b'0' {
                    left_out = Digits::First;
                }
            }
        }
        Some((Decimal { sign, significand, exponent }, left_out))
    }

    /// Returns the nearest float, which is infinite if the number is past the range of the type.
    #[inline(always)]
    pub(super) fn nearest<F: Binary>(self) -> F {
        nearest(self.sign, self.significand, self.exponent)
    }

    /// Returns the number with the last digit of the significand one higher. The significand has at most 19 digits.
    pub(super) fn next(self) -> Decimal {
        let significand = self.significand + 1;
        Decimal { significand, ..self }
    }
}

/// Which digits of a number a [`Decimal`] has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Digits {
    /// All of them, or all but some zeros at the end.
    All,
    /// The first ones. The number is above the decimal and below the [next](Decimal::next) one.
    First,
}

/// What the spelling of a number shows about it at first sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelling {
    /// It's this integer, written with up to 16 digits and nothing else but a sign. `-0` is 0.
    Integer(i64),
    /// It has a point, no exponent, and its last digit isn't zero. So it isn't an integer.
    Fraction,
    /// It can be anything.
    Other,
}

impl Spelling {
    /// Looks at the first and the last bytes of `number`.
    #[inline]
    pub(super) fn of(number: &Number) -> Spelling {
        let text = number.as_str().as_bytes();
        let is_negative = text.first() == Some(&b'-');
        let digits = text.len() - usize::from(is_negative);
        // The first word loses a byte to the sign, so it has seven of them for certain.
        if digits > TAIL + 7 {
            return Spelling::Other;
        }
        let (head, middle, last) = words(text);
        let (in_last, in_middle) = (digits.min(8), digits.saturating_sub(8).min(8));
        // The first word has the bytes that the last two don't, and some of theirs once more.
        let in_head = digits.saturating_sub(TAIL);
        let head = Tail(if is_negative { head >> 8 } else { head });
        let is_whole = last.has_only_digits(in_last) && middle.has_only_digits(in_middle) && head.starts_with_digits(in_head);
        if is_whole {
            if in_head > 0 {
                return Spelling::Other;
            }
            let magnitude = (middle.integer(in_middle) * 100_000_000 + last.integer(in_last)).cast_signed();
            return Spelling::Integer(if is_negative { -magnitude } else { magnitude });
        }
        if last.ends_with_zero() || Tail(head.0 | middle.0 | last.0).has_letter() {
            Spelling::Other
        } else {
            Spelling::Fraction
        }
    }
}

/// Returns the first eight bytes of `text`, the eight before the last eight, and the last eight.
///
/// If the text is shorter than that, there are zero bytes after the end of the first word and before the start of the
/// last one. The one in the middle has nothing to say about the bytes before the start of the text.
#[inline(always)]
fn words(text: &[u8]) -> (u64, Tail, Tail) {
    let length = text.len();
    let (Some(first), Some(last)) = (text.first_chunk(), text.last_chunk()) else {
        let word = short_word(text);
        return (word, Tail(0), Tail(word << (8 * (8 - length) % 64)));
    };
    let (first, last) = (u64::from_le_bytes(*first), Tail(u64::from_le_bytes(*last)));
    let middle = match text.get(length.wrapping_sub(16)..).and_then(<[u8]>::first_chunk) {
        Some(middle) => u64::from_le_bytes(*middle),
        // The end of these bytes is `length - 8`, and that's how many of the first word belong to them.
        None => first << (8 * (16 - length) % 64),
    };
    (first, Tail(middle), last)
}

#[cfg(test)]
mod tests {
    use crate::number::{
        Number,
        decimal::{Decimal, Digits, Spelling},
    };
    use alloc::{format, string::String};

    /// What each way makes of `text`, where the first one can say that the text is too long for it.
    fn both(text: &str) -> (Option<Decimal>, Option<Decimal>) {
        let number = Number::from_text(text);
        let any = Decimal::of_any(number).filter(|(_, digits)| *digits == Digits::All);
        (Decimal::of_short(number), any.map(|(decimal, _)| decimal))
    }

    /// The first `length` of many digits, none of which is like its neighbours.
    fn some_digits(length: usize) -> String {
        "9172836450918273645".chars().cycle().take(length).collect()
    }

    /// Every number of digits before and after the point, with and without a sign and an exponent. The short way has to
    /// find the same digits as the long one, or say that there are too many.
    #[test]
    fn both_ways_find_the_same_digits() {
        for whole in 1..=20 {
            for fraction in 0..=20 {
                for sign in ["", "-"] {
                    for exponent in ["", "e5", "E-7", "e+12", "e-300", "e0000005", "e00000000000000000000005"] {
                        let point = if fraction == 0 { "" } else { "." };
                        let text = format!("{sign}{}{point}{}{exponent}", some_digits(whole), some_digits(fraction));
                        let (short, any) = both(&text);
                        assert!(short.is_none() || short == any, "{text}: {short:?} {any:?}");
                        let is_short = whole + sign.len() <= 7 && whole + fraction <= 19 && exponent.len() <= 8;
                        assert_eq!(short.is_some(), is_short, "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_number_that_is_too_long_keeps_its_first_digits() {
        let decimal = |text: &str| Decimal::of_any(Number::from_text(text)).unwrap();
        let (first, digits) = decimal("-1234567890.12345678901e5");
        assert_eq!(digits, Digits::First);
        assert_eq!(first, both("-1234567890.123456789e5").1.unwrap());
        assert_eq!(first.next(), both("-1234567890.123456790e5").1.unwrap());
        // Zeros in front don't count, and neither do those at the end.
        assert_eq!(decimal("0.00000000001234567890123456789").1, Digits::All);
        assert_eq!(decimal("1234567890123456789000.000"), (both("1234567890123456789e3").1.unwrap(), Digits::All));
        assert_eq!(Decimal::of_any(Number::from_text("1e99999999999")), None);
    }

    /// What the first look shows of every short number, against what its digits say.
    #[test]
    fn the_first_look_tells_integers_and_fractions_apart() {
        let look = |text: &str| Spelling::of(Number::from_text(text));
        for length in 1..=26 {
            let digits = some_digits(length);
            let integer = if length <= 16 { digits.parse().ok() } else { None };
            assert_eq!(look(&digits), integer.map_or(Spelling::Other, Spelling::Integer));
            assert_eq!(
                look(&format!("-{digits}")),
                integer.map_or(Spelling::Other, |integer: i64| Spelling::Integer(-integer))
            );
            for at in 1..length {
                let (before, behind) = digits.split_at(at);
                for sign in ["", "-"] {
                    let expected = if length < 23 && !digits.ends_with('0') {
                        Spelling::Fraction
                    } else {
                        Spelling::Other
                    };
                    assert_eq!(look(&format!("{sign}{before}.{behind}")), expected, "{sign}{before}.{behind}");
                    assert_eq!(look(&format!("{sign}{before}.{behind}0")), Spelling::Other);
                    for exponent in ["e", "E", "e+", "e-"] {
                        assert_eq!(look(&format!("{sign}{before}{exponent}{behind}")), Spelling::Other);
                        assert_eq!(look(&format!("{sign}1.5{before}{exponent}{behind}")), Spelling::Other);
                    }
                }
            }
        }
        assert_eq!(
            (look("-0"), look("0.0"), look("0")),
            (Spelling::Integer(0), Spelling::Other, Spelling::Integer(0))
        );
    }
}
