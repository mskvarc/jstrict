//! The parts of a number, which are its text again when they are joined.

use jstrict::{Document, Number};
use proptest::{option, prelude::*};

use crate::{cases, number};

/// The parts of a number in the order of the grammar: whether there is a minus, the integer, the fraction and the exponent.
type Parts<'a> = (bool, &'a str, Option<&'a str>, Option<&'a str>);

/// What `parts` finds in a number.
fn found(number: &Number) -> Parts<'_> {
    let parts = number.parts();
    (parts.has_minus(), parts.integer(), parts.fraction(), parts.exponent())
}

/// The text of a number from its parts, with an `e` in front of the exponent.
pub(crate) fn joined(number: &Number) -> String {
    let (minus, integer, fraction, exponent) = found(number);
    let sign = if minus { "-" } else { "" };
    let fraction = fraction.map(|digits| format!(".{digits}")).unwrap_or_default();
    let exponent = exponent.map(|digits| format!("e{digits}")).unwrap_or_default();
    format!("{sign}{integer}{fraction}{exponent}")
}

/// The first two numbers are from RFC 8259 section 6, and the next two from section 13.
#[test]
fn a_number_has_the_parts_that_the_grammar_names() {
    let expected: [(&str, Parts<'_>); 12] = [
        ("1E400", (false, "1", None, Some("400"))),
        ("3.141592653589793238462643383279", (false, "3", Some("141592653589793238462643383279"), None)),
        ("-122.026020", (true, "122", Some("026020"), None)),
        ("38793", (false, "38793", None, None)),
        ("0", (false, "0", None, None)),
        ("-0", (true, "0", None, None)),
        ("-0.0e-0", (true, "0", Some("0"), Some("-0"))),
        ("1e-7", (false, "1", None, Some("-7"))),
        ("1.50E+007", (false, "1", Some("50"), Some("+007"))),
        ("0.001", (false, "0", Some("001"), None)),
        ("1000", (false, "1000", None, None)),
        ("1e99999999999999999999", (false, "1", None, Some("99999999999999999999"))),
    ];
    for (text, parts) in expected {
        assert_eq!(found(&number(text)), parts, "{text}");
    }
}

/// The document lives longer than the parts from which the digits come.
#[test]
fn the_digits_live_as_long_as_the_number() {
    let doc = Document::parse("[-1.25e2]").unwrap();
    let digits = {
        let parts = doc.root().as_array().and_then(|items| items.get(0)?.as_number()).map(Number::parts).unwrap();
        (parts.integer(), parts.fraction(), parts.exponent())
    };
    assert_eq!(digits, ("1", Some("25"), Some("2")));
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn a_number_made_of_parts_has_these_parts(
        minus: bool,
        integer in "0|[1-9][0-9]{0,40}",
        fraction in option::of("[0-9]{1,40}"),
        exponent in option::of("[+-]?[0-9]{1,30}"),
        mark in "[eE]",
    ) {
        let sign = if minus { "-" } else { "" };
        let point = fraction.as_ref().map(|digits| format!(".{digits}")).unwrap_or_default();
        let power = exponent.as_ref().map(|digits| format!("{mark}{digits}")).unwrap_or_default();
        let number = number(&format!("{sign}{integer}{point}{power}"));
        prop_assert_eq!(found(&number), (minus, integer.as_str(), fraction.as_deref(), exponent.as_deref()));
    }
}
