//! The float nearest to an integer times a power of ten.
//!
//! This is the algorithm of Eisel and Lemire, from "Number Parsing at a Gigabyte per Second" (Software: Practice and
//! Experience 51, 2021). It multiplies the integer by the highest bits of the power, and the product has enough bits to
//! decide how to round. Mushtak and Lemire prove that for every integer of 64 bits in "Fast Number Parsing Without
//! Fallback" (Software: Practice and Experience 53, 2023), so there's nothing left for a slower way to decide.

#![expect(
    clippy::inline_always,
    reason = "this is the end of a conversion that has to be one function, as `decimal` explains"
)]

mod powers;

use crate::number::normal::Sign;
use core::ops::Neg;

/// The number of bits that an `f64` stores of its significand.
const FRACTION_BITS: u32 = 52;

/// From here on, a division isn't tried. An `f64` holds somewhat larger integers too, but this is where the 16th digit
/// starts, and most lists have numbers with the same number of digits. So the CPU can predict the branch.
const MOST_DIVIDED: u64 = 1 << 50;

/// The bits of the `f64` 2^52.
const TWO_TO_THE_52: u64 = (1023 + 52) << 52;

/// The powers of ten that an `f64` holds exactly, as far as they are used.
const TENS: [f64; 20] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19,
];

/// A float type of IEEE 754 with at most 64 bits.
pub(crate) trait Binary: Copy + Neg<Output = Self> {
    /// The number of bits that are stored of the significand.
    const FRACTION_BITS: u32;
    /// The biased exponent of infinity.
    const INFINITE: i32;
    /// The power of two that the biased exponent 1 stands for, negated.
    const BIAS: i32 = Self::INFINITE / 2;
    /// The powers of ten with which an integer of 64 bits can lie exactly between two floats.
    const TIES: (i32, i32);

    /// Returns `significand / 10^digits`, rounded once, or `None` if this type can't do that exactly.
    fn quotient(significand: u64, digits: u64) -> Option<Self>;

    /// Returns the float with these bits. The type has no more than those that can be set.
    fn of_bits(bits: u64) -> Self;

    /// Whether it's neither infinite nor NaN.
    fn is_finite(self) -> bool;
}

impl Binary for f64 {
    const FRACTION_BITS: u32 = FRACTION_BITS;
    const INFINITE: i32 = 0x7ff;
    const TIES: (i32, i32) = (-4, 23);

    /// Both sides of the division are floats without rounding, so IEEE 754 makes its result the nearest one. That's
    /// quicker than the products, and short numbers are the most common ones.
    #[inline(always)]
    fn quotient(significand: u64, digits: u64) -> Option<f64> {
        // On x86 without SSE2, a division is rounded twice.
        if cfg!(all(target_arch = "x86", not(target_feature = "sse2"))) || significand >= MOST_DIVIDED {
            return None;
        }
        let divisor = TENS.get(usize::try_from(digits).ok()?)?;
        // The significand as the fraction of a float between 2^52 and 2^53, whose last bit stands for one.
        let (above, two_to_the_52) = (f64::from_bits(TWO_TO_THE_52 | significand), f64::from_bits(TWO_TO_THE_52));
        Some((above - two_to_the_52) / divisor)
    }

    #[inline]
    fn of_bits(bits: u64) -> f64 {
        f64::from_bits(bits)
    }

    #[inline]
    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

impl Binary for f32 {
    const FRACTION_BITS: u32 = 23;
    const INFINITE: i32 = 0xff;
    const TIES: (i32, i32) = (-17, 10);

    #[inline(always)]
    fn quotient(_significand: u64, _digits: u64) -> Option<f32> {
        None
    }

    #[inline]
    fn of_bits(bits: u64) -> f32 {
        f32::from_bits((bits & 0xffff_ffff) as u32)
    }

    #[inline]
    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

/// Returns the float nearest to `significand * 10^exponent` with this sign, which is infinite if that is past the range of
/// the type. A tie goes to the float whose last bit is 0.
#[inline(always)]
pub(super) fn nearest<F: Binary>(sign: Sign, significand: u64, exponent: i64) -> F {
    let quotient = u64::try_from(-exponent).ok().and_then(|digits| F::quotient(significand, digits));
    let float = quotient.unwrap_or_else(|| F::of_bits(bits::<F>(significand, exponent)));
    match sign {
        Sign::Plus => float,
        Sign::Minus => -float,
    }
}

/// Returns the bits of that float without its sign.
#[inline(always)]
fn bits<F: Binary>(significand: u64, exponent: i64) -> u64 {
    let infinite = u64::from(F::INFINITE.unsigned_abs()) << F::FRACTION_BITS;
    if significand == 0 {
        return 0;
    }
    let Some((power, exponent)) = i32::try_from(exponent).ok().and_then(|exponent| Some((powers::of_five(exponent)?, exponent))) else {
        return if exponent < 0 { 0 } else { infinite };
    };
    let zeros = significand.leading_zeros();
    // One bit more than the float has decides how to round, and the product can have a zero in front.
    let kept = F::FRACTION_BITS + 3;
    let (high, low) = product(significand << zeros, power, u64::MAX >> kept);
    let carried = high >> 63;
    let cut = 64 - kept + carried as u32;
    let mut fraction = high >> cut;
    // 217706 / 2^16 is close enough to the binary logarithm of 10 for every exponent in the table.
    let power_of_two = ((exponent * 217_706) >> 16) + 63;
    let biased = power_of_two + carried as i32 - zeros.cast_signed() + F::BIAS;
    if biased <= 0 {
        return subnormal::<F>(fraction, 1 - biased);
    }
    if low <= 1 {
        fraction = tie::<F>(fraction, exponent, fraction << cut == high);
    }
    if biased >= F::INFINITE {
        return infinite;
    }
    fraction = (fraction >> 1) + (fraction & 1);
    // The highest bit of the fraction isn't stored, and as a part of this sum it's one more for the exponent. If the
    // fraction has carried into the bit above that, it's two more and all other bits are 0, which is right as well.
    (u64::from(biased.unsigned_abs() - 1) << F::FRACTION_BITS) + fraction
}

/// Returns `fraction` without its last bit if that's what decides, and the number lies exactly between two floats, of which
/// the lower one is even. `is_exact` says whether nothing is below the fraction.
#[cold]
#[inline(never)]
fn tie<F: Binary>(fraction: u64, exponent: i32, is_exact: bool) -> u64 {
    let is_tie = is_exact && F::TIES.0 <= exponent && exponent <= F::TIES.1;
    if is_tie && fraction & 3 == 1 { fraction & !1 } else { fraction }
}

/// Returns the bits of a float below the normal ones. `fraction` has one bit more than the type, and `shift` is how many
/// of its bits are below those of the smallest float.
#[cold]
fn subnormal<F: Binary>(fraction: u64, shift: i32) -> u64 {
    let fraction = fraction.checked_shr(shift.unsigned_abs()).unwrap_or(0);
    // If this rounds up to the smallest normal float, the carry is its exponent.
    (fraction >> 1) + (fraction & 1)
}

/// Returns the highest 128 bits of `significand` times `power`. They can be too small by one, unless a bit of the first 64
/// outside of `undecided` is 0.
#[inline]
fn product(significand: u64, power: (u64, u64), undecided: u64) -> (u64, u64) {
    let (mut high, mut low) = wide_product(significand, power.0);
    // What the lower half of the power adds matters only if it can carry through all these bits.
    if high & undecided == undecided {
        let (sum, carries) = low.overflowing_add(wide_product(significand, power.1).0);
        low = sum;
        high += u64::from(carries);
    }
    (high, low)
}

/// Returns the higher and the lower half of a product.
#[inline]
fn wide_product(left: u64, right: u64) -> (u64, u64) {
    let product = u128::from(left) * u128::from(right);
    ((product >> 64) as u64, (product & 0xffff_ffff_ffff_ffff) as u64)
}
