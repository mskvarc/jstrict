//! A document whose source is compact is written by a copy of it. That must not show.

use jstrict::{Document, ValueRef, View};
use proptest::{
    collection::vec,
    prelude::{Just, Strategy, prop_oneof, proptest},
};

use crate::random_values;

/// A text of JSON without whitespace, in its tokens.
fn tokens() -> impl Strategy<Value = Vec<String>> {
    let token = |text: &str| vec![text.to_owned()];
    let string = || {
        prop_oneof![
            Just(r#""""#),
            Just(r#""a""#),
            Just(r#"" b ""#),
            Just(r#""\n""#),
            Just(r#""\u0061""#),
            Just(r#""\/""#),
            Just("\"é日\"")
        ]
    };
    let leaf = prop_oneof![Just("null"), Just("true"), Just("0"), Just("-1.50E+3"), string(),];
    leaf.prop_map(token).prop_recursive(5, 60, 6, move |inner| {
        let array = vec(inner.clone(), 0..6).prop_map(move |items| [token("["), items.join(&",".to_owned()), token("]")].concat());
        let member = (string(), inner).prop_map(move |(key, value)| [token(key), token(":"), value].concat());
        let object = vec(member, 0..6).prop_map(move |members| [token("{"), members.join(&",".to_owned()), token("}")].concat());
        prop_oneof![array, object]
    })
}

/// The value and each part of it is written as its copy, which has no source.
fn check(value: ValueRef<'_>) {
    let copy = value.to_value();
    assert_eq!(value.to_string(), copy.to_string(), "{:?}", value.source());
    assert_eq!(format!("{value:#}"), format!("{copy:#}"), "{:?}", value.source());
    match value.view() {
        View::Array(items) => items.iter().for_each(check),
        View::Object(object) => object.iter().for_each(|(_, value)| check(value)),
        View::Null | View::Bool(_) | View::Number(_) | View::String(_) => {}
    }
}

proptest! {
    #![proptest_config(random_values())]

    #[test]
    fn a_document_and_its_parts_are_written_like_their_copies(tokens in tokens(), gaps in vec((0..200_usize, prop_oneof![Just(" "), Just("\n"), Just("\t\r")]), 0..3)) {
        let mut spaced = tokens.clone();
        for (place, gap) in gaps {
            let place = place % (spaced.len() + 1);
            spaced.insert(place, gap.to_owned());
        }
        for text in [tokens.concat(), spaced.concat()] {
            check(Document::parse(&text).unwrap().root());
        }
    }
}
