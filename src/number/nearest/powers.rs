//! The powers of ten that a float can need, as the 128 highest bits of a power of five.
//!
//! `10^q` is `5^q * 2^q`, and the power of two only moves the point. So [`of_five`] is all that a conversion has to look
//! up. The compiler computes the table from the definition, with integers that are long enough to hold every digit.

/// How many powers the table has below `5^0`. A number of up to 19 digits times a smaller power of ten is nearest to
/// zero.
const BELOW_ONE: usize = 342;

/// How many powers the table has from `5^0` on. One times a larger power of ten is past the range of an `f64`.
const FROM_ONE: usize = 309;

/// The smallest exponent in the table.
const SMALLEST: i32 = -342;

/// A power whose divisor has at most this many fives is rounded up, and every other one down.
///
/// With such a divisor, a number of 64 bits can lie exactly between two floats, and its product must not look as if it
/// were below the middle. With more fives, there's no such number.
const ROUNDED_UP: usize = 27;

/// The 64 highest bits of a power of five, and the 64 bits after them. The highest bit of the first is always set.
type Power = (u64, u64);

/// The powers, from the smallest exponent to the largest one.
static POWERS: [Power; BELOW_ONE + FROM_ONE] = powers();

/// Returns the bits of `5^exponent`, or `None` if it isn't in the table.
#[inline]
pub(super) fn of_five(exponent: i32) -> Option<Power> {
    POWERS.get(usize::try_from(exponent.checked_sub(SMALLEST)?).ok()?).copied()
}

/// Computes the table.
const fn powers() -> [Power; BELOW_ONE + FROM_ONE] {
    let mut powers = [(0, 0); BELOW_ONE + FROM_ONE];
    let (mut below_one, mut from_one) = powers.split_at_mut(BELOW_ONE);
    // The lowest two words stay 0, so there are always 128 bits to take.
    let mut product = [0_u64; 14];
    product[2] = 1;
    while let Some((power, rest)) = from_one.split_first_mut() {
        *power = highest_bits(&product);
        multiply_by_five(&mut product);
        from_one = rest;
    }
    // Rounding down after each division gives the same as one division by the whole power. 342 fives take 795 of the
    // 1,024 bits, so more than 128 are left at the end.
    let mut quotient = [0_u64; 16];
    quotient[15] = 1 << 63;
    let mut fives = 0;
    while let Some((power, rest)) = below_one.split_last_mut() {
        divide_by_five(&mut quotient);
        fives += 1;
        *power = highest_bits(&quotient);
        if fives <= ROUNDED_UP {
            // The lowest bits of these powers aren't all ones, so there's nothing to carry.
            power.1 += 1;
        }
        below_one = rest;
    }
    powers
}

/// Multiplies the integer by 5. Its words start with the lowest one, and the highest one has room.
const fn multiply_by_five(words: &mut [u64]) {
    let mut carry = 0;
    let mut rest = words;
    while let Some((word, higher)) = rest.split_first_mut() {
        let product = (*word as u128) * 5 + carry;
        *word = (product & 0xffff_ffff_ffff_ffff) as u64;
        carry = product >> 64;
        rest = higher;
    }
}

/// Divides the integer by 5 and rounds down. Its words start with the lowest one.
const fn divide_by_five(words: &mut [u64]) {
    let mut remainder = 0;
    let mut rest = words;
    while let Some((word, lower)) = rest.split_last_mut() {
        let dividend = remainder << 64 | *word as u128;
        // The remainder is below 5, so the quotient fits into a word.
        *word = ((dividend / 5) & 0xffff_ffff_ffff_ffff) as u64;
        remainder = dividend % 5;
        rest = lower;
    }
}

/// Returns the 128 highest bits of the integer, from its highest bit that is set. The rest is cut off.
const fn highest_bits(words: &[u64]) -> Power {
    let mut words = words;
    while let [rest @ .., 0] = words {
        words = rest;
    }
    let [.., third, second, first] = words else { return (0, 0) };
    let shift = first.leading_zeros();
    let highest = ((*first as u128) << 64 | *second as u128) << shift | (*third as u128) << shift >> 64;
    ((highest >> 64) as u64, (highest & 0xffff_ffff_ffff_ffff) as u64)
}

#[cfg(test)]
mod tests {
    use crate::number::nearest::powers::{BELOW_ONE, FROM_ONE, Power, ROUNDED_UP, SMALLEST, of_five};
    use alloc::{vec, vec::Vec};
    use core::cmp::Ordering;

    /// An integer of any length, whose lowest word comes first.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Integer(Vec<u32>);

    impl Integer {
        /// The 128 bits of a power, plus `more`.
        fn of((high, low): Power, more: u128) -> Integer {
            let bits = (u128::from(high) << 64 | u128::from(low)) + more;
            Integer((0..4).map(|word| u32::try_from(bits >> (32 * word) & 0xffff_ffff).unwrap()).collect())
        }

        /// The integer times `factor`, `count` times.
        fn times(mut self, factor: u32, count: usize) -> Integer {
            for _ in 0..count {
                let mut carry = 0;
                for word in &mut self.0 {
                    let product = u64::from(*word) * u64::from(factor) + carry;
                    *word = u32::try_from(product & 0xffff_ffff).unwrap();
                    carry = product >> 32;
                }
                if carry > 0 {
                    self.0.push(u32::try_from(carry).unwrap());
                }
            }
            self
        }

        /// The number of bits.
        fn bits(&self) -> usize {
            let zeros = self.0.iter().rev().take_while(|word| **word == 0).count();
            let highest = self.0.iter().rev().nth(zeros).unwrap();
            32 * (self.0.len() - zeros) - highest.leading_zeros() as usize
        }

        /// The order of the two integers.
        fn cmp(&self, other: &Integer) -> Ordering {
            let word = |integer: &Integer, at: usize| integer.0.get(at).copied().unwrap_or(0);
            let mut places = (0..self.0.len().max(other.0.len())).rev();
            places
                .find_map(|at| Some(word(self, at).cmp(&word(other, at))).filter(|order| order.is_ne()))
                .unwrap_or(Ordering::Equal)
        }
    }

    #[test]
    fn a_power_from_one_on_has_the_highest_bits_of_the_product() {
        for exponent in (0..FROM_ONE).step_by(if cfg!(miri) { 37 } else { 1 }) {
            let power = of_five(exponent.try_into().unwrap()).unwrap();
            let exact = Integer(vec![1]).times(5, exponent);
            // Both get as many bits as the longer one has.
            let bits = exact.bits().max(128);
            let exact = exact.clone().times(2, bits - exact.bits());
            assert_ne!(Integer::of(power, 0).times(2, bits - 128).cmp(&exact), Ordering::Greater, "{exponent}");
            assert_eq!(Integer::of(power, 1).times(2, bits - 128).cmp(&exact), Ordering::Greater, "{exponent}");
        }
    }

    #[test]
    fn a_power_below_one_has_the_highest_bits_of_the_quotient() {
        for fives in (1..=BELOW_ONE).step_by(if cfg!(miri) { 37 } else { 1 }) {
            let power = of_five(-i32::try_from(fives).unwrap()).unwrap();
            // The quotient is `2^bits / 5^fives`, with 128 bits before the point.
            let bits = Integer(vec![1]).times(5, fives).bits() + 127;
            let dividend = Integer(vec![1]).times(2, bits);
            let (high, low) = power;
            // The quotient is never a whole number, so it lies between two of them.
            let below = Integer::of(if fives <= ROUNDED_UP { (high, low - 1) } else { power }, 0);
            let above = Integer::of(power, u128::from(fives > ROUNDED_UP));
            assert_eq!(below.times(5, fives).cmp(&dividend), Ordering::Less, "{fives}");
            assert_eq!(above.times(5, fives).cmp(&dividend), Ordering::Greater, "{fives}");
        }
    }

    #[test]
    fn the_table_ends_on_both_sides() {
        assert_eq!(of_five(SMALLEST - 1), None);
        assert_eq!(of_five(309), None);
        assert_eq!((of_five(i32::MAX), of_five(i32::MIN)), (None, None));
    }
}
