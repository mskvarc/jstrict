//! Random values and random types there and back.
//!
//! `PROPTEST_CASES` sets the number of random cases of each property, which is 500 without it.

use std::{collections::BTreeMap, env};

use jstrict::{Document, NumberBuf, Object, Value, from_slice, from_value, to_string, to_value};
use proptest::{
    collection::{btree_map, vec},
    option,
    prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest},
};
use serde::{Deserialize, Serialize};

/// How many cases each property runs.
pub(crate) fn cases() -> ProptestConfig {
    let cases = env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok());
    ProptestConfig::with_cases(cases.unwrap_or(500))
}

/// A number with any spelling.
pub(crate) fn numbers() -> impl Strategy<Value = NumberBuf> {
    "-?(0|[1-9][0-9]{0,40})(\\.[0-9]{1,40})?([eE][+-]?[0-9]{1,5})?".prop_map(|text| text.parse().unwrap())
}

/// A value with every kind in it, with duplicate keys too.
pub(crate) fn values() -> impl Strategy<Value = Value> {
    let scalars = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        numbers().prop_map(Value::from),
        any::<String>().prop_map(Value::from),
    ];
    scalars.prop_recursive(6, 60, 6, |parts| {
        let keys = prop_oneof!["[ab]", any::<String>()];
        prop_oneof![
            vec(parts.clone(), 0..6).prop_map(Value::from),
            vec((keys, parts), 0..6).prop_map(|members| members.into_iter().collect::<Object>().into()),
        ]
    })
}

/// A type with a part of each kind.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Model {
    exact: NumberBuf,
    any: Vec<Value>,
    double: f64,
    single: f32,
    wide: (i128, u128),
    text: String,
    letter: char,
    maybe: Option<bool>,
    numbered: BTreeMap<i16, Shape>,
    next: Option<Box<Model>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Shape {
    Empty,
    One(u64),
    Two(i8, String),
    Named { any: Value },
}

/// A variant with any content.
fn shapes() -> impl Strategy<Value = Shape> {
    prop_oneof![
        Just(Shape::Empty),
        any::<u64>().prop_map(Shape::One),
        any::<(i8, String)>().prop_map(|(number, text)| Shape::Two(number, text)),
        values().prop_map(|any| Shape::Named { any }),
    ]
}

/// A model without another one inside.
fn single_models() -> impl Strategy<Value = Model> {
    let finite = any::<(f64, f32)>().prop_filter("JSON has finite numbers only", |(double, single)| double.is_finite() && single.is_finite());
    let scalars = any::<(i128, u128, String, char, Option<bool>)>();
    let parts = (numbers(), vec(values(), 0..3), finite, scalars, btree_map(any::<i16>(), shapes(), 0..3));
    parts.prop_map(|(exact, any, (double, single), (low, high, text, letter, maybe), numbered)| Model {
        exact,
        any,
        double,
        single,
        wide: (low, high),
        text,
        letter,
        maybe,
        numbered,
        next: None,
    })
}

/// A model with or without another one inside.
fn models() -> impl Strategy<Value = Model> {
    (single_models(), option::of(single_models())).prop_map(|(model, next)| Model {
        next: next.map(Box::new),
        ..model
    })
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn a_value_stays_what_it_is(value in values()) {
        let text = value.to_string();
        let doc = Document::parse(&text).unwrap();
        prop_assert_eq!(&to_value(&value).unwrap().to_string(), &text);
        prop_assert_eq!(&to_value(&doc).unwrap().to_string(), &text);
        prop_assert_eq!(&from_value::<Value>(&value).unwrap().to_string(), &text);
        prop_assert_eq!(&from_value::<Value>(&doc).unwrap().to_string(), &text);
    }

    #[test]
    fn a_type_comes_back_with_every_bit(model in models()) {
        let text = to_string(&model).unwrap();
        let read: Model = from_slice(text.as_bytes()).unwrap();
        prop_assert_eq!(read.double.to_bits(), model.double.to_bits());
        prop_assert_eq!(read.single.to_bits(), model.single.to_bits());
        prop_assert_eq!(&to_string(&read).unwrap(), &text);
        prop_assert_eq!(from_value::<Model>(&to_value(&model).unwrap()).unwrap(), read);
    }

    #[test]
    fn a_number_in_another_format_is_the_same_number_or_an_error(number in numbers()) {
        let mut cbor = Vec::new();
        match ciborium::into_writer(&number, &mut cbor) {
            Ok(()) if number.to_i128().is_none() || number.to_f64().is_some() => prop_assert_eq!(ciborium::from_reader::<NumberBuf, _>(&*cbor).unwrap(), number),
            Ok(()) => prop_assert_eq!(ciborium::from_reader::<u128, _>(&*cbor).ok(), number.to_u128()),
            Err(error) => {
                prop_assert!(error.to_string().contains(number.as_str()));
                prop_assert!(number.to_f64().is_none());
            }
        }
    }
}
