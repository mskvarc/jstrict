//! What a conversion or a comparison allocates: at most the texts of its numbers and a constant, whatever their values.

use std::{
    hash::{BuildHasher, RandomState},
    hint::black_box,
};

use jstrict::NumberBuf;

use crate::allocator::most_held;

/// The most bytes that a call holds beside those that were there before it.
fn most_allocated<T>(call: impl FnOnce() -> T) -> usize {
    let (answer, most) = most_held(call);
    black_box(answer);
    most
}

/// The bytes that a call may allocate beside the length of its texts: a sign, a point and two exponents that fit an
/// integer type.
const CONSTANT: usize = 64;

#[test]
fn no_call_allocates_more_than_its_texts() {
    let (zeros, nines, few_nines) = ("0".repeat(1_000_000), "9".repeat(1_000_000), "9".repeat(41));
    let texts = [
        "1.5".to_owned(),
        "1e30".to_owned(),
        "1e999999999".to_owned(),
        "-7.25e-999999999".to_owned(),
        "0e999999999".to_owned(),
        format!("1e{few_nines}"),
        format!("1e-{few_nines}"),
        format!("1e{nines}"),
        format!("-1.5e-{nines}"),
        format!("1e{zeros}1"),
        nines.clone(),
        format!("1{zeros}"),
        format!("0.{zeros}1"),
        format!("0.{zeros}1e1000001"),
        format!("{nines}.{nines}e-{nines}"),
    ];
    let hasher = RandomState::new();
    for text in &texts {
        let number: NumberBuf = text.parse().unwrap();
        let conversions = [
            most_allocated(|| number.to_i64()),
            most_allocated(|| number.to_u64()),
            most_allocated(|| number.to_i128()),
            most_allocated(|| number.to_u128()),
            most_allocated(|| number.to_f64()),
            most_allocated(|| number.to_f32()),
            most_allocated(|| number.to_f64_rounded()),
            most_allocated(|| number.to_f32_rounded()),
            most_allocated(|| hasher.hash_one(&number)),
        ];
        let limit = text.len() + CONSTANT;
        assert!(
            conversions.iter().all(|bytes| *bytes <= limit),
            "{conversions:?} bytes for {} of {text:.20}",
            text.len()
        );
        // The same value with another text, so that the values are compared.
        let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
        let other: NumberBuf = format!("{mantissa}{}e{exponent}", if mantissa.contains('.') { "0" } else { ".0" })
            .parse()
            .unwrap();
        assert_eq!(number, other);
        let compared = most_allocated(|| number == other);
        assert!(compared <= 2 * limit, "{compared} bytes for two of {} of {text:.20}", text.len());
    }
}
