//! Integers out of numbers of any spelling.

use jstrict::{Number, NumberBuf, ShapeError, ShapeErrorKind};
use proptest::prelude::{any, prop_assert_eq, proptest};

use crate::{cases, number, respelled};

/// What a number is in each of the four types.
fn integers(text: &str) -> (Option<i64>, Option<u64>, Option<i128>, Option<u128>) {
    let number = number(text);
    (number.to_i64(), number.to_u64(), number.to_i128(), number.to_u128())
}

#[test]
fn the_value_counts_and_not_the_spelling() {
    let same = |integer: u8| (Some(integer.into()), Some(integer.into()), Some(integer.into()), Some(integer.into()));
    for (text, integer) in [
        ("0", 0),
        ("-0", 0),
        ("0.00", 0),
        ("-0e-5", 0),
        ("7", 7),
        ("1.0", 1),
        ("100e-2", 1),
        ("0.01E+2", 1),
        ("12.50e1", 125),
        ("2e2", 200),
        ("0.2e3", 200),
    ] {
        assert_eq!(integers(text), same(integer), "{text}");
    }
    assert_eq!(integers("-1.2e1"), (Some(-12), None, Some(-12), None));
}

#[test]
fn a_fraction_is_no_integer() {
    for text in [
        "1.5",
        "0.1",
        "-0.5",
        "1e-1",
        "15e-1",
        "100e-3",
        "1.0000000000000000000000000000000000000000001",
        "1e-999999999",
    ] {
        assert_eq!(integers(text), (None, None, None, None), "{text}");
    }
}

#[test]
fn an_exponent_costs_nothing_whatever_its_size() {
    let nines = "9".repeat(40);
    for text in ["1e999999999".to_owned(), "-1e39".to_owned(), format!("1e{nines}"), format!("1e-{nines}")] {
        assert_eq!(integers(&text), (None, None, None, None), "{text}");
    }
    for text in ["0e999999999".to_owned(), format!("0e{nines}"), format!("-0.0e-{nines}")] {
        assert_eq!(integers(&text), (Some(0), Some(0), Some(0), Some(0)), "{text}");
    }
    let (many, zeros) = (100_000, "0".repeat(100_000));
    assert_eq!(number(&format!("7{zeros}e-{many}")).to_i64(), Some(7));
    assert_eq!(number(&format!("0.{zeros}7e{length}", length = many + 1)).to_u64(), Some(7));
}

/// Checks that a type has both ends of its range in every spelling, and nothing past them.
macro_rules! assert_ranges {
    ($($integer:ident: $below:literal, $above:literal;)*) => {$(
        for end in [$integer::MIN, $integer::MAX] {
            for text in [format!("{end}"), format!("{end}.0"), format!("{end}.00e+0")] {
                assert_eq!($integer::try_from(&*number(&text)), Ok(end), "{text}");
            }
            assert_eq!($integer::try_from(&*NumberBuf::from(end)), Ok(end));
        }
        assert_eq!($integer::try_from(&*number(&format!("{}00e-2", $integer::MAX))), Ok($integer::MAX));
        for text in [$below, $above] {
            for text in [text.to_owned(), format!("{text}.0"), format!("{text}0e-1"), format!("{text}e1")] {
                let error = $integer::try_from(&*number(&text)).unwrap_err();
                assert_eq!(error.kind(), ShapeErrorKind::UnrepresentableNumber, "{text}");
                assert_eq!(error.number().map(Number::as_str), Some(&*text));
            }
        }
    )*};
}

#[test]
fn a_type_has_every_integer_of_its_range_and_no_other_one() {
    assert_ranges! {
        i8: "-129", "128";
        i16: "-32769", "32768";
        i32: "-2147483649", "2147483648";
        i64: "-9223372036854775809", "9223372036854775808";
        i128: "-170141183460469231731687303715884105729", "170141183460469231731687303715884105728";
        u8: "-1", "256";
        u16: "-1", "65536";
        u32: "-1", "4294967296";
        u64: "-1", "18446744073709551616";
        u128: "-1", "340282366920938463463374607431768211456";
    }
    let error: ShapeError = isize::try_from(&*number("1e30")).unwrap_err();
    assert_eq!(error.kind(), ShapeErrorKind::UnrepresentableNumber);
    assert_eq!((usize::try_from(&*number("1e3")), isize::try_from(&*number("-1e3"))), (Ok(1000), Ok(-1000)));
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn an_integer_comes_back_from_every_spelling(bits in any::<i128>(), shift in 0_u32..128, places in 0_usize..60, zeros in 0_usize..60) {
        let integer = bits >> shift;
        let text = respelled(integer < 0, &integer.unsigned_abs().to_string(), places, zeros);
        let expected = (integer.try_into().ok(), integer.try_into().ok(), Some(integer), integer.try_into().ok());
        prop_assert_eq!(integers(&text), expected, "{}", text);
        prop_assert_eq!(integers(&integer.to_string()), expected);
    }

    #[test]
    fn a_fraction_of_any_length_is_seen(bits in any::<u128>(), shift in 0_u32..128, places in 0_usize..60) {
        let text = respelled(false, &format!("{}1", bits >> shift), places, 0);
        // The digits before the exponent are ten times an integer and one, so a tenth of them is none.
        let (digits, exponent) = text.split_once('e').unwrap();
        let tenth = format!("{digits}e{}", exponent.parse::<i128>().unwrap() - 1);
        prop_assert_eq!(integers(&tenth), (None, None, None, None), "{}", tenth);
    }
}
