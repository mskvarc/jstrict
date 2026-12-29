//! A short number, whose digits are found without a loop.
//!
//! [`Measured`] knows how many digits a number has before and after its point. Whoever has just found the number in a text
//! knows that already. For a number on its own, [`Measured::of`] finds it out with a look at the first word and the last
//! two. All its digits are then in these words, and only the point has to be taken out.

#![expect(
    clippy::inline_always,
    reason = "these are the parts of a conversion that has to stay in registers, as `decimal` explains"
)]

use crate::{
    number::{
        Number,
        decimal::{DIGITS, Decimal, POWERS},
        normal::Sign,
    },
    scan::{
        self,
        digits::{Head, LAST_BYTES, eight_digits, first_digits, has_letter, has_only_digits, last_digits, short_word},
    },
};

/// How many digits the last two words of a number have.
const TAIL: usize = 16;

/// The most bytes that an exponent has here, with its letter and its sign. An `i32` holds any with so few digits.
const LONGEST_EXPONENT: usize = 8;

/// A number, and how many digits it has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Measured<'a> {
    /// The sign.
    pub(crate) sign: Sign,
    /// The digits and the point, and maybe more of the text in front of them.
    pub(crate) up_to_the_end: &'a [u8],
    /// The first eight bytes after the sign. If the digits end before they do, no other digit comes right after them.
    pub(crate) head: u64,
    /// How many digits there are before the point.
    pub(crate) whole: usize,
    /// How many digits there are after the point.
    pub(crate) fraction: usize,
    /// The exponent that the number is written with, or 0.
    pub(crate) exponent: i32,
}

/// An integer of up to 19 digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortInteger {
    /// Zero or more.
    Unsigned(u64),
    /// Below zero.
    Negative(i64),
}

impl ShortInteger {
    /// Returns the integer with this sign and magnitude, or `None` if it's below the range of an `i64`. `-0` is 0.
    #[inline(always)]
    pub(crate) fn new(sign: Sign, magnitude: u64) -> Option<ShortInteger> {
        match sign {
            Sign::Plus => Some(ShortInteger::Unsigned(magnitude)),
            Sign::Minus if magnitude == 0 => Some(ShortInteger::Unsigned(0)),
            Sign::Minus => 0_i64.checked_sub_unsigned(magnitude).map(ShortInteger::Negative),
        }
    }
}

impl<'a> Measured<'a> {
    /// Measures the number `text`, or returns `None` if it has more than 24 bytes before its exponent.
    #[inline(always)]
    pub(super) fn of(text: &'a [u8]) -> Option<Measured<'a>> {
        let (sign, unsigned) = without_sign(text);
        match Words::of(unsigned) {
            Some(words) if !has_letter(words.first | words.middle | words.last) => Some(Measured::without_exponent(sign, unsigned, words.first)),
            Some(_) | None => Measured::with_exponent(sign, unsigned),
        }
    }

    /// Measures a number that has no exponent. `head` is its first word.
    #[inline(always)]
    fn without_exponent(sign: Sign, digits: &'a [u8], head: u64) -> Measured<'a> {
        let whole = scan::digits(head.to_le_bytes());
        Measured {
            sign,
            up_to_the_end: digits,
            head,
            whole,
            // What comes after the digits before the point is the point.
            fraction: (digits.len() - whole).saturating_sub(1),
            exponent: 0,
        }
    }

    /// Measures a number that may have an exponent.
    #[inline(never)]
    fn with_exponent(sign: Sign, unsigned: &'a [u8]) -> Option<Measured<'a>> {
        // An exponent is short, so its letter is close to the end.
        let from_the_end = unsigned.iter().rev().take(LONGEST_EXPONENT).position(u8::is_ascii_alphabetic)?;
        let (digits, written) = unsigned.split_at_checked(unsigned.len() - from_the_end - 1)?;
        let words = Words::of(digits)?;
        Some(Measured {
            exponent: exponent_of(written)?,
            ..Measured::without_exponent(sign, digits, words.first)
        })
    }

    /// Returns the number as a decimal in the fewest steps, or `None` if it has more than eight digits before the point, more
    /// than 16 after it or more than 19 in all, or if there are fewer than 16 bytes up to its last digit.
    ///
    /// Up to these limits, nothing here depends on how many digits there are.
    #[inline(always)]
    pub(super) fn decimal_at_once(self) -> Option<Decimal> {
        let block = self.up_to_the_end.last_chunk()?;
        if self.whole > 8 || self.whole + self.fraction > DIGITS {
            return None;
        }
        let whole = eight_digits(first_digits(self.head, self.whole));
        Some(Decimal {
            sign: self.sign,
            significand: whole * POWERS.get(self.fraction)? + scan::last_integer(block, LAST_BYTES.get(self.fraction)?),
            exponent: i64::from(self.exponent) - i64::from(u8::try_from(self.fraction).ok()?),
        })
    }

    /// Returns the same for a number that [`of`](Measured::of) has measured and that is probably long enough for one load.
    #[inline(always)]
    pub(super) fn decimal_of_long(self) -> Option<Decimal> {
        // Eight digits before the point can be the first of more.
        if self.whole > 7 {
            return None;
        }
        self.decimal_at_once().or_else(|| self.decimal())
    }

    /// Returns the number as a decimal, or `None` if it has more than seven digits before the point or more than 19 in all.
    #[inline(always)]
    pub(super) fn decimal(self) -> Option<Decimal> {
        let Measured {
            sign,
            up_to_the_end,
            head,
            whole,
            fraction,
            exponent,
        } = self;
        let head = Head::new(head);
        // A single zero before the point is no digit of the significand.
        if whole > 7 || fraction > DIGITS || whole + fraction > DIGITS + usize::from(head.starts_with_zero()) {
            return None;
        }
        let word = |bytes: &[u8; 8]| u64::from_le_bytes(*bytes);
        // The first word has room for seven digits with the point between them. What it can't hold comes from the end of the
        // text. Most lists have numbers of one length, so the CPU knows in advance which of the three it will be.
        let significand = if whole + fraction <= 7 {
            eight_digits(head.digits(fraction))
        } else if whole + fraction <= 15 {
            let in_last = fraction.clamp(1, 8);
            let last = last_digits(word(up_to_the_end.last_chunk()?), in_last);
            let (first, last) = scan::two_integers(head.digits(fraction - in_last), last);
            first * POWERS.get(in_last)? + last
        } else {
            let in_tail = fraction.clamp(9, TAIL);
            let ([middle, last], []) = up_to_the_end.last_chunk::<TAIL>()?.as_chunks() else {
                return None;
            };
            let first = eight_digits(head.digits(fraction - in_tail));
            let (middle, last) = scan::two_integers(last_digits(word(middle), in_tail - 8), last_digits(word(last), 8));
            first * POWERS.get(in_tail)? + middle * 100_000_000 + last
        };
        Some(Decimal {
            sign,
            significand,
            exponent: i64::from(exponent) - i64::from(u8::try_from(fraction).ok()?),
        })
    }

    /// Returns the integer if it's written with up to 19 digits, no point and no exponent other than 0. `-0` is 0.
    #[inline(always)]
    pub(crate) fn integer(self) -> Option<ShortInteger> {
        if self.fraction != 0 || self.exponent != 0 {
            return None;
        }
        ShortInteger::new(self.sign, magnitude(self.head, self.up_to_the_end)?)
    }
}

/// Returns the number `text` as a decimal if it fits into a word without its sign, with seven bytes at most, and has no
/// exponent. Most measured values and prices are that short, and nothing here depends on how many digits there are.
#[inline(always)]
pub(super) fn decimal_in_a_word(text: &[u8]) -> Option<Decimal> {
    let (sign, unsigned) = without_sign(text);
    if unsigned.len() > 7 {
        return None;
    }
    let word = short_word(unsigned);
    if has_letter(word) {
        return None;
    }
    // The digits end at the point, or at the first of the zero bytes behind an integer.
    let head = Head::new(word);
    let fraction = (unsigned.len() - head.whole()).saturating_sub(1);
    Some(Decimal {
        sign,
        significand: eight_digits(head.digits(fraction)),
        exponent: -i64::from(u8::try_from(fraction).ok()?),
    })
}

/// What the spelling of a number shows about it at first sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelling {
    /// It's an integer, written with up to 19 digits and nothing else but a sign.
    Integer(ShortInteger),
    /// It has a point, no exponent, and its last digit isn't zero. So it isn't an integer.
    Fraction,
    /// It can be anything.
    Other,
}

impl Spelling {
    /// Looks at the first word of `number` and at the last two.
    #[inline(always)]
    pub(super) fn of(number: &Number) -> Spelling {
        let (sign, unsigned) = without_sign(number.as_str().as_bytes());
        let Some(words) = Words::of(unsigned) else { return Spelling::Other };
        if words.has_only_digits {
            let measured = Measured {
                sign,
                up_to_the_end: unsigned,
                head: words.first,
                whole: unsigned.len(),
                fraction: 0,
                exponent: 0,
            };
            return measured.integer().map_or(Spelling::Other, Spelling::Integer);
        }
        if unsigned.ends_with(b"0") || has_letter(words.first | words.middle | words.last) {
            Spelling::Other
        } else {
            Spelling::Fraction
        }
    }
}

/// Returns the integer that `digits` are, which are up to 19. `head` is their first word, as in [`Measured`].
#[inline(always)]
pub(crate) fn magnitude(head: u64, digits: &[u8]) -> Option<u64> {
    let word = |bytes: &[u8; 8]| u64::from_le_bytes(*bytes);
    match digits.len() {
        count @ 1..=8 => Some(eight_digits(first_digits(head, count))),
        count @ 9..=16 => {
            let last = first_digits(word(digits.last_chunk()?), 8);
            let (first, last) = scan::two_integers(first_digits(head, count - 8), last);
            Some(first * 100_000_000 + last)
        }
        count @ 17..=DIGITS => {
            let ([middle, last], []) = digits.last_chunk::<TAIL>()?.as_chunks() else {
                return None;
            };
            let first = eight_digits(first_digits(head, count - TAIL));
            let (middle, last) = scan::two_integers(first_digits(word(middle), 8), first_digits(word(last), 8));
            Some((first * 100_000_000 + middle) * 100_000_000 + last)
        }
        _ => None,
    }
}

/// Returns the exponent that is `written` with its letter, or `None` if it's too long.
#[inline]
pub(crate) fn exponent_of(written: &[u8]) -> Option<i32> {
    let (is_negative, digits) = match written {
        [_, b'-', digits @ ..] => (true, digits),
        [_, b'+', digits @ ..] | [_, digits @ ..] => (false, digits),
        [] => return None,
    };
    if written.len() > LONGEST_EXPONENT {
        return None;
    }
    let exponent = digits.iter().fold(0, |exponent, digit| exponent * 10 + i32::from(digit - b'0'));
    Some(if is_negative { -exponent } else { exponent })
}

/// Splits the text of a number into its sign and the rest.
#[inline(always)]
fn without_sign(text: &[u8]) -> (Sign, &[u8]) {
    match text {
        [b'-', unsigned @ ..] => (Sign::Minus, unsigned),
        unsigned => (Sign::Plus, unsigned),
    }
}

/// All bytes of a number of up to 24 bytes, in words that can overlap.
struct Words {
    /// The first eight bytes, or all of them with zero bytes after the end.
    first: u64,
    /// The eight bytes before the last eight. If there are none, it's like the first word.
    middle: u64,
    /// The last eight bytes. If there are fewer, it's like the first word.
    last: u64,
    /// Whether all bytes of the number are digits.
    has_only_digits: bool,
}

impl Words {
    /// Returns the words of a number without its sign, or `None` if it's too long.
    #[inline(always)]
    fn of(unsigned: &[u8]) -> Option<Words> {
        let length = unsigned.len();
        let (Some(first), Some(last)) = (unsigned.first_chunk(), unsigned.last_chunk()) else {
            let word = short_word(unsigned);
            return Some(Words {
                first: word,
                middle: word,
                last: word,
                // The bytes after the end are made digits as well.
                has_only_digits: has_only_digits(word | u64::from_le_bytes(*b"00000000") << (8 * length)),
            });
        };
        if length > TAIL + 8 {
            return None;
        }
        let (first, last) = (u64::from_le_bytes(*first), u64::from_le_bytes(*last));
        let middle = match unsigned.get(length.wrapping_sub(TAIL)..).and_then(<[u8]>::first_chunk) {
            Some(middle) => u64::from_le_bytes(*middle),
            None => first,
        };
        Some(Words {
            first,
            middle,
            last,
            has_only_digits: has_only_digits(first & middle & last),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::number::{
        Number,
        measured::{
            ShortInteger::{self, Negative, Unsigned},
            Spelling,
        },
    };
    use alloc::{format, string::String};

    /// The first `length` of many digits, none of which is like its neighbours.
    fn some_digits(length: usize) -> String {
        "9172836450918273645".chars().cycle().take(length).collect()
    }

    /// What the first look shows of every short number, against what its digits say.
    #[test]
    fn the_first_look_tells_integers_and_fractions_apart() {
        let look = |text: &str| Spelling::of(Number::from_text(text));
        let integer = |integer: Option<ShortInteger>| integer.map_or(Spelling::Other, Spelling::Integer);
        for length in (1..=26).step_by(if cfg!(miri) { 5 } else { 1 }) {
            let digits = some_digits(length);
            let (unsigned, negative) = (digits.parse().ok(), format!("-{digits}").parse().ok());
            let is_short = length <= 19;
            assert_eq!(look(&digits), integer(unsigned.filter(|_| is_short).map(Unsigned)), "{digits}");
            assert_eq!(look(&format!("-{digits}")), integer(negative.filter(|_| is_short).map(Negative)), "-{digits}");
            for at in 1..length {
                let (before, behind) = digits.split_at(at);
                for sign in ["", "-"] {
                    let is_seen = length < 24 && !digits.ends_with('0');
                    let expected = if is_seen { Spelling::Fraction } else { Spelling::Other };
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
            (Spelling::Integer(Unsigned(0)), Spelling::Other, Spelling::Integer(Unsigned(0)))
        );
        assert_eq!(look("-9223372036854775808"), Spelling::Integer(Negative(i64::MIN)));
        assert_eq!(look("-9223372036854775809"), Spelling::Other);
    }
}
