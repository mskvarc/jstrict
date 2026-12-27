//! What `json!` accepts and builds, from outside the crate as every caller uses it.

use jstrict::{Array, Document, Kind, Number, NumberBuf, Object, ParseError, Str, Value, ValueRef, json};
use std::borrow::Cow;

/// The text of the number.
fn number(value: &Value) -> Option<&str> {
    value.as_number().map(Number::as_str)
}

#[test]
fn every_kind_of_literal_becomes_its_kind() {
    assert_eq!(json!(null).kind(), Kind::Null);
    assert_eq!(json!(false).as_bool(), Some(false));
    assert_eq!(json!("a\"b").as_str(), Some("a\"b"));
    assert_eq!(json!([]).as_array().map(|array| array.len()), Some(0));
    assert_eq!(json!({}).as_object().map(Object::len), Some(0));
    assert_eq!(number(&json!(7)), Some("7"));
    assert_eq!(number(&json!(-7)), Some("-7"));
    assert_eq!(number(&json!(-0)), Some("-0"));
    assert_eq!(number(&json!(0)), Some("0"));
    assert_eq!(number(&json!(7_u8)), Some("7"));
}

#[test]
fn an_integer_literal_can_be_longer_than_32_bits() {
    assert_eq!(number(&json!(1_766_620_800_000)), Some("1766620800000"));
    let list = json!([-9_223_372_036_854_775_809]);
    assert_eq!(list.as_array().and_then(|list| list.first()).and_then(number), Some("-9223372036854775809"));
}

#[test]
fn a_float_literal_keeps_its_digits() {
    assert_eq!(number(&json!(1.50)), Some("1.50"));
    assert_eq!(number(&json!(-0.0)), Some("-0.0"));
    assert_eq!(number(&json!(1e3)), Some("1e3"));
    assert_eq!(number(&json!(1_000.5f64)), Some("1000.5"));
    let list = json!([0.10, -2.0]);
    let numbers = list.as_array().map(|list| list.iter().filter_map(number).collect::<Vec<_>>());
    assert_eq!(numbers, Some(["0.10", "-2.0"].into()));
}

/// Negates a literal, which can have a minus of its own.
macro_rules! negated {
    ($literal:literal) => {
        json!(-$literal)
    };
}

#[test]
fn a_second_minus_takes_back_the_first() {
    assert_eq!((number(&negated!(0)), number(&negated!(-0))), (Some("-0"), Some("0")));
    assert_eq!((number(&negated!(0.0)), number(&negated!(-0.0))), (Some("-0.0"), Some("0.0")));
    assert_eq!((number(&negated!(-7)), number(&negated!(-1.50))), (Some("7"), Some("1.50")));
}

#[test]
fn values_and_keys_are_expressions() {
    let (key, number_of) = ("b", 2);
    let value = json!({"a": number_of + 1, key: -number_of, ("c".repeat(2)): String::from("d"), "e": [number_of, [null],],});
    let Some(object) = value.as_object() else {
        panic!("an object literal is an object");
    };
    assert_eq!(object.keys().collect::<Vec<_>>(), ["a", "b", "cc", "e"]);
    assert_eq!(object.get_last("a").and_then(number), Some("3"));
    assert_eq!(object.get_last("b").and_then(number), Some("-2"));
    assert_eq!(object.get_last("cc").and_then(Value::as_str), Some("d"));
    let nested = object.get_last("e").map(ValueRef::from).and_then(ValueRef::as_array);
    assert_eq!(
        nested.map(|items| items.iter().map(ValueRef::kind).collect::<Vec<_>>()),
        Some([Kind::Number, Kind::Array].into())
    );
}

/// A type of a program that turns into a value.
#[derive(Clone)]
struct Celsius(i64);

impl From<Celsius> for Value {
    fn from(degrees: Celsius) -> Value {
        json!({"celsius": degrees.0})
    }
}

impl From<&Celsius> for Value {
    fn from(degrees: &Celsius) -> Value {
        degrees.clone().into()
    }
}

#[test]
fn an_option_holds_every_type_that_can_stand_alone() {
    let (inside, outside) = (Some(Celsius(21)), None::<Celsius>);
    let document = Document::parse("[1.50]").unwrap();
    let value = json!({"in": &inside, "out": &outside, "document": Some(&document), "root": Some(document.root())});
    assert_eq!(value.to_string(), r#"{"in":{"celsius":21},"out":null,"document":[1.50],"root":[1.50]}"#);
    assert_eq!(json!([inside, outside, Some('a'), Some(&"b")]).to_string(), r#"[{"celsius":21},null,"a","b"]"#);
    // A float has to say what it does when it is NaN.
    let share = Some(0.5);
    let share = share.map(Value::try_from).transpose().unwrap();
    assert_eq!(json!([share, vec![json!(1)]]).to_string(), "[0.5,[1]]");
}

#[test]
fn a_key_is_borrowed_as_a_value_is() {
    let (first, second) = (String::from("a"), String::from("b"));
    let value = json!({&first: 1, "c": {&second: &first}, &second: -2, &first: [&second], (&second): first.len()});
    assert_eq!(value.to_string(), r#"{"a":1,"c":{"b":"a"},"b":-2,"a":["b"],"b":1}"#);
    assert_eq!((first, second), ("a".to_owned(), "b".to_owned()));
}

#[test]
fn a_duplicate_key_is_a_member_twice() {
    let value = json!({"a": 1, "a": 2});
    assert_eq!(value.as_object().map(|object| object.get_all("a").count()), Some(2));
}

#[test]
fn everything_that_becomes_a_value_can_stand_in_a_literal() -> Result<(), ParseError> {
    let text = "a".to_owned();
    let doc = Document::parse(r#"{"list":[1.50],"object":{"b":2}}"#)?;
    let (value, array, object) = (json!([1]), Array::from([2]), Object::from([("c", 3)]));
    let (string, number) = (Str::from("d"), NumberBuf::from(4));
    let root = doc.root().as_object();
    let list = root.and_then(|root| root.get_last("list")).and_then(ValueRef::as_array);
    let inner = root.and_then(|root| root.get_last("object")).and_then(ValueRef::as_object);
    let (Some(list), Some(inner)) = (list, inner) else {
        panic!("the document has a list and an object");
    };
    let texts = json!([
        text.clone(),
        &text,
        text.as_str(),
        Cow::from("b"),
        Box::<str>::from("c"),
        'd',
        string.clone(),
        &string
    ]);
    assert_eq!(texts.to_string(), r#"["a","a","a","b","c","d","d","d"]"#);
    let numbers = json!([
        1_i8,
        2_u8,
        3_i16,
        4_u16,
        5_i32,
        6_u32,
        7_i64,
        8_u64,
        9_i128,
        10_u128,
        11_isize,
        12_usize,
        &number,
        number.clone(),
        &*number
    ]);
    assert_eq!(numbers.to_string(), "[1,2,3,4,5,6,7,8,9,10,11,12,4,4,4]");
    let parts = json!([
        true,
        &value,
        value,
        &array,
        array,
        &object,
        object,
        vec![Value::Null],
        &doc,
        doc.root(),
        list,
        inner
    ]);
    assert_eq!(
        parts.to_string(),
        r#"[true,[1],[1],[2],[2],{"c":3},{"c":3},[null],{"list":[1.50],"object":{"b":2}},{"list":[1.50],"object":{"b":2}},[1.50],{"b":2}]"#
    );
    Ok(())
}

#[test]
fn a_value_is_any_expression_and_a_comma_may_end_a_list() {
    let (count, name) = (3, "roof");
    let value = json!({
        "if": if count > 2 { "many" } else { "few" },
        "match": match count { 3 => 1, _ => 0 },
        "not": !name.is_empty(),
        "negative": -count,
        "path": u64::from(3_u8),
        "macro": format!("{name}-{count}"),
        "call": name.to_uppercase(),
        "block": ({ let mut double = count; double *= 2; double }),
        "nested": [[], [{}, {"a": [name,],},],],
    });
    assert_eq!(
        value.to_string(),
        r#"{"if":"many","match":1,"not":true,"negative":-3,"path":3,"macro":"roof-3","call":"ROOF","block":6,"nested":[[],[{},{"a":["roof"]}]]}"#
    );
}

/// Builds an array and an object with the items and the members 16 times.
macro_rules! sixteen_times {
    ([$($i:tt)*] {$($m:tt)*}) => {
        (
            json!([$($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)* $($i)*]),
            json!({$($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)* $($m)*}),
        )
    };
}

/// The compiler allows 128 steps of a macro that calls itself.
#[test]
fn a_literal_can_have_more_parts_than_a_macro_has_steps() {
    let (array, object) = sixteen_times!(
        [1, "b", [], {}, 1, "b", [], {}, 1, "b", [], {}, 1, "b", [], {},]
        {"a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {}, "a": 1, "b": {},}
    );
    assert_eq!(array.as_array().map(|array| array.len()), Some(256));
    assert_eq!(object.as_object().map(Object::len), Some(256));
}

#[test]
fn what_an_iterator_over_a_list_gives_can_stand_in_a_literal() {
    let (ids, tags, letters, on) = ([1_u32, 2], ["a", "b"], ['x', 'y'], &true);
    let items = ids.iter().zip(&tags).zip(&letters);
    let list: Array = items
        .map(|((id, tag), letter)| json!({"id": id, "tag": tag, "letter": letter, "on": on}))
        .collect();
    assert_eq!(
        list.to_string(),
        r#"[{"id":1,"tag":"a","letter":"x","on":true},{"id":2,"tag":"b","letter":"y","on":true}]"#
    );
    assert_eq!(json!([&7, &-7_i8, &u128::MAX]).to_string(), "[7,-7,340282366920938463463374607431768211455]");
}

#[test]
fn a_block_is_a_value_in_parentheses_and_a_literal_can_have_a_type() {
    assert_eq!(json!([({ 1 + 1 }), 'c', 7_u8, "a"]).to_string(), r#"[2,"c",7,"a"]"#);
}
