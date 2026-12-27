//! What an object answers for a key.

use jstrict::{Array, Document, Location, Object, ObjectRef, ShapeError, ShapeErrorKind, Value, ValueRef, json};
#[cfg(feature = "std")]
use std::collections::HashMap;
use std::{borrow::Cow, collections::BTreeMap};

/// One member with the key `one`, three with `three`, and one with `null`.
const TEXT: &str = r#"{"three":1,"one":2,"three":3,"null":null,"three":4}"#;

/// The object of [`TEXT`].
fn object() -> Object {
    Value::parse(TEXT).unwrap().try_into().unwrap()
}

/// The kind of the error, if there is one.
fn kind<T>(result: Result<T, ShapeError>) -> Option<ShapeErrorKind> {
    result.err().map(|error| error.kind())
}

/// The line and the column of a place.
fn line_and_column(place: Location) -> (usize, usize) {
    (place.line(), place.column())
}

#[test]
fn each_lookup_says_what_it_does_with_none_one_and_several() {
    let object = object();
    assert_eq!(kind(object.get_required("none")), Some(ShapeErrorKind::MissingKey));
    assert_eq!(object.get_required("one"), Ok(&json!(2)));
    assert_eq!(kind(object.get_required("three")), Some(ShapeErrorKind::DuplicateKey));
    assert_eq!(object.get_optional("none"), Ok(None));
    assert_eq!(object.get_optional("one"), Ok(Some(&json!(2))));
    assert_eq!(kind(object.get_optional("three")), Some(ShapeErrorKind::DuplicateKey));
    assert_eq!(
        ["none", "one", "three"].map(|key| object.get_last(key)),
        [None, Some(&json!(2)), Some(&json!(4))]
    );
    assert_eq!(object.get_all("none").count(), 0);
    assert!(object.get_all("one").eq([&json!(2)]));
    assert!(object.get_all("three").eq([&json!(1), &json!(3), &json!(4)]));
    assert_eq!(["none", "one", "three", "One"].map(|key| object.contains_key(key)), [false, true, true, false]);
}

#[test]
fn a_reference_answers_as_the_object_does() {
    let (object, document) = (object(), Document::parse(TEXT).unwrap());
    let value = Value::from(&object);
    let members = document.root().as_object().unwrap();
    for reference in [ObjectRef::from(&object), members] {
        for key in ["none", "one", "three", "null"] {
            let whole = ValueRef::from(reference);
            let required = object.get_required(key).map(ValueRef::from).map_err(|error| error.kind());
            assert_eq!(reference.get_required(key).map_err(|error| error.kind()), required);
            assert_eq!(whole.get_required(key).map_err(|error| error.kind()), required);
            assert_eq!(value.get_required(key).map(ValueRef::from).map_err(|error| error.kind()), required);
            let optional = object.get_optional(key).map(|value| value.map(ValueRef::from)).map_err(|error| error.kind());
            assert_eq!(reference.get_optional(key).map_err(|error| error.kind()), optional);
            assert_eq!(whole.get_optional(key).map_err(|error| error.kind()), optional);
            assert_eq!(document.get_required(key).map_err(|error| error.kind()), required);
            assert_eq!(document.get_optional(key).map_err(|error| error.kind()), optional);
            assert_eq!(
                value.get_optional(key).map(|value| value.map(ValueRef::from)).map_err(|error| error.kind()),
                optional
            );
            assert_eq!(reference.get_last(key), object.get_last(key).map(ValueRef::from));
            assert_eq!(whole.get_last(key), Ok(reference.get_last(key)));
            assert!(whole.get_all(key).unwrap().eq(reference.get_all(key)));
            assert_eq!(value.get_last(key), Ok(object.get_last(key)));
            assert!(value.get_all(key).unwrap().eq(object.get_all(key)));
            assert!(reference.get_all(key).eq(object.get_all(key).map(ValueRef::from)));
            assert_eq!(reference.contains_key(key), object.contains_key(key));
        }
    }
}

#[test]
fn a_lookup_to_change_finds_the_same_value() {
    let mut object = object();
    assert_eq!(kind(object.get_required_mut("none")), Some(ShapeErrorKind::MissingKey));
    assert_eq!(kind(object.get_required_mut("three")), Some(ShapeErrorKind::DuplicateKey));
    assert_eq!(kind(object.get_optional_mut("three")), Some(ShapeErrorKind::DuplicateKey));
    assert!(object.get_optional_mut("none").unwrap().is_none() && object.get_last_mut("none").is_none());
    *object.get_required_mut("one").unwrap() = 5.into();
    *object.get_optional_mut("null").unwrap().unwrap() = 6.into();
    *object.get_last_mut("three").unwrap() = 7.into();
    let mut value = Value::from(object);
    assert_eq!(value.to_string(), r#"{"three":1,"one":5,"three":3,"null":6,"three":7}"#);
    *value.get_required_mut("one").unwrap() = 8.into();
    *value.get_optional_mut("null").unwrap().unwrap() = 9.into();
    *value.get_last_mut("three").unwrap().unwrap() = 10.into();
    assert_eq!(value.to_string(), r#"{"three":1,"one":8,"three":3,"null":9,"three":10}"#);
    assert_eq!(value.get_last_mut("none"), Ok(None));
    assert_eq!(kind(json!([]).get_last_mut("a")), Some(ShapeErrorKind::WrongKind));
}

#[test]
fn a_member_with_null_is_there() {
    let object = object();
    assert_eq!(object.get_required("null"), Ok(&Value::Null));
    assert_eq!(object.get_optional("null"), Ok(Some(&Value::Null)));
    assert_eq!(object.get_last("null"), Some(&Value::Null));
    assert!(object.get_all("null").eq([&Value::Null]) && object.contains_key("null"));
}

#[test]
fn a_failed_lookup_says_where() {
    let document = Document::parse("[\n {\"a\": 1,\n  \"b\": 2, \"b\": 3},\n  7]").unwrap();
    let items: Vec<_> = document.root().as_array().unwrap().iter().collect();
    let missing = items[0].get_required("c").unwrap_err();
    assert_eq!((missing.kind(), missing.key()), (ShapeErrorKind::MissingKey, Some("c")));
    assert_eq!(missing.location().map(line_and_column), Some((2, 2)));
    for duplicate in [items[0].get_required("b").unwrap_err(), items[0].get_optional("b").unwrap_err()] {
        assert_eq!((duplicate.kind(), duplicate.key()), (ShapeErrorKind::DuplicateKey, Some("b")));
        assert_eq!(duplicate.location().map(line_and_column), Some((3, 11)));
        assert_eq!(duplicate.first_key_location().map(line_and_column), Some((3, 3)));
    }
    for wrong in [
        items[1].get_required("a").unwrap_err(),
        items[1].get_optional("a").unwrap_err(),
        items[1].get_last("a").unwrap_err(),
        items[1].get_all("a").unwrap_err(),
    ] {
        assert_eq!(wrong.kind(), ShapeErrorKind::WrongKind);
        assert_eq!(wrong.location().map(line_and_column), Some((4, 3)));
    }
    for value in [json!(null), json!(true), json!(7), json!("a"), json!(["a"])] {
        assert_eq!(kind(value.get_last("a")), Some(ShapeErrorKind::WrongKind));
        assert_eq!(kind(value.get_all("a")), Some(ShapeErrorKind::WrongKind));
    }
}

/// A type of a program with an error of its own.
#[derive(Debug, PartialEq)]
struct Even(u8);

/// Why there is no [`Even`].
#[derive(Debug, PartialEq)]
enum NotEven {
    /// The number is odd.
    Odd(u8),
    /// The lookup or the first conversion has failed.
    Shape(ShapeErrorKind),
}

impl From<ShapeError> for NotEven {
    fn from(error: ShapeError) -> NotEven {
        NotEven::Shape(error.kind())
    }
}

impl TryFrom<ValueRef<'_>> for Even {
    type Error = NotEven;

    fn try_from(value: ValueRef<'_>) -> Result<Even, NotEven> {
        let number = u8::try_from(value)?;
        if number % 2 == 0 { Ok(Even(number)) } else { Err(NotEven::Odd(number)) }
    }
}

#[test]
fn a_member_is_read_as_a_type() {
    let text = r#"{"text":"a","null":null,"two":1,"two":2,"even":2,"odd":3,"large":300}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    let object = value.as_object().unwrap();
    macro_rules! check {
        ($($json:expr),*) => {$(
            assert_eq!($json.read_required("text"), Ok("a"));
            assert_eq!($json.read_optional("text"), Ok(Some(String::from("a"))));
            assert_eq!(($json.read_required("even"), $json.read_optional("even")), (Ok(Even(2)), Ok(Some(Even(2)))));
            for key in ["none", "null"] {
                assert_eq!($json.read_optional::<Even>(key), Ok(None));
            }
            for (key, error) in [
                ("none", NotEven::Shape(ShapeErrorKind::MissingKey)),
                ("null", NotEven::Shape(ShapeErrorKind::WrongKind)),
                ("two", NotEven::Shape(ShapeErrorKind::DuplicateKey)),
                ("text", NotEven::Shape(ShapeErrorKind::WrongKind)),
                ("large", NotEven::Shape(ShapeErrorKind::UnrepresentableNumber)),
                ("odd", NotEven::Odd(3)),
            ] {
                if !["none", "null"].contains(&key) {
                    assert_eq!($json.read_optional::<Even>(key).as_ref(), Err(&error));
                }
                assert_eq!($json.read_required::<Even>(key), Err(error));
            }
        )*};
    }
    check!(
        object,
        value,
        ObjectRef::from(object),
        document,
        document.root(),
        document.root().as_object().unwrap()
    );
    // The error has the place of the lookup or of the conversion.
    let lookup = document.root().read_optional::<u8>("two").unwrap_err();
    assert_eq!(Err(lookup), document.root().get_optional("two"));
    let conversion = document.root().read_optional::<u8>("large").unwrap_err();
    assert_eq!(conversion.location(), document.root().get_required("large").unwrap().location());
}

#[test]
fn a_list_is_read_as_a_vec() {
    let text = r#"{"even":[4,2.0],"none":[],"odd":[2,3,"a"],"nested":[["a"],[]],"text":"a"}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    macro_rules! check {
        ($($json:expr),*) => {$(
            assert_eq!($json.read_required("even"), Ok(vec![Even(4), Even(2)]));
            assert_eq!($json.read_optional("none"), Ok(Some(Vec::<Even>::new())));
            assert_eq!($json.read_optional::<Vec<Even>>("absent"), Ok(None));
            assert_eq!($json.read_required::<Vec<Even>>("odd"), Err(NotEven::Odd(3)));
            assert_eq!($json.read_required::<Vec<Even>>("text"), Err(NotEven::Shape(ShapeErrorKind::WrongKind)));
            assert_eq!($json.read_required("nested"), Ok(vec![vec!["a"], vec![]]));
        )*};
    }
    check!(value, document, document.root(), value.as_object().unwrap());
    assert_eq!(Vec::<u8>::try_from(value.get_required("even").unwrap()), Ok(vec![4, 2]));
    let error = document.read_required::<Vec<u8>>("odd").unwrap_err();
    assert_eq!(error.location().map(|place| place.path_in(text)).as_deref(), Some("/odd/2"));
    let any = r#"{"any":[null,true,1.50,"a",[],{}]}"#;
    let (value, document) = (Value::parse(any).unwrap(), Document::parse(any).unwrap());
    let items: Vec<Value> = document.read_required("any").unwrap();
    assert_eq!(document.read_required::<Vec<ValueRef<'_>>>("any").unwrap(), items);
    assert_eq!(value.read_required("any"), Ok(items.clone()));
    assert!(Value::from(items).is_identical(document.get_required("any").unwrap()));
    assert_eq!(kind(document.root().read_required::<Vec<Value>>("none")), Some(ShapeErrorKind::MissingKey));
    assert_eq!(kind(Vec::<Value>::try_from(document.root())), Some(ShapeErrorKind::WrongKind));
    assert_eq!(kind(Vec::<ValueRef<'_>>::try_from(document.root())), Some(ShapeErrorKind::WrongKind));
}

#[test]
fn an_object_without_duplicate_keys_is_read_as_a_map() {
    let text = r#"{"even":{"b":4,"a":2.0},"none":{},"odd":{"a":2,"b":3,"c":"x"},"twice":{"a":3,"b":2,"b":4},"text":"a"}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    macro_rules! check {
        ($map:ident, $($json:expr),*) => {$(
            assert_eq!($json.read_required("even"), Ok($map::from([("a", Even(2)), ("b", Even(4))])));
            assert_eq!($json.read_required("even"), Ok($map::from([(String::from("a"), Even(2)), (String::from("b"), Even(4))])));
            assert_eq!($json.read_required("none"), Ok($map::<String, Even>::new()));
            assert_eq!($json.read_optional::<$map<String, Even>>("absent"), Ok(None));
            assert_eq!($json.read_required::<$map<String, Even>>("odd"), Err(NotEven::Odd(3)));
            assert_eq!($json.read_required::<$map<&str, Even>>("twice"), Err(NotEven::Shape(ShapeErrorKind::DuplicateKey)));
            assert_eq!($json.read_required::<$map<&str, Even>>("text"), Err(NotEven::Shape(ShapeErrorKind::WrongKind)));
            assert_eq!($map::<&str, u8>::try_from($json.get_required("even").unwrap()), Ok($map::from([("a", 2), ("b", 4)])));
        )*};
    }
    check!(BTreeMap, value, document, document.root(), value.as_object().unwrap());
    #[cfg(feature = "std")]
    check!(HashMap, value, document, document.root(), value.as_object().unwrap());
    macro_rules! check_any {
        ($map:ident, $($json:expr),*) => {$(
            let any = $json.read_required::<$map<String, Value>>("odd").unwrap();
            assert_eq!(any, $map::from([("a", json!(2)), ("b", json!(3)), ("c", json!("x"))].map(|(key, value)| (key.into(), value))));
            assert_eq!($json.read_required::<$map<&str, Value>>("odd").unwrap().get("c"), any.get("c"));
            let references = $json.read_required::<$map<String, ValueRef<'_>>>("odd").unwrap();
            assert!(references.len() == 3 && any.iter().all(|(key, value)| references.get(key).is_some_and(|there| there == value)));
            assert_eq!($json.read_required::<$map<&str, ValueRef<'_>>>("odd").unwrap().get("c"), references.get("c"));
            assert_eq!(kind($json.read_required::<$map<String, ValueRef<'_>>>("twice")), Some(ShapeErrorKind::DuplicateKey));
            assert_eq!(kind($json.read_required::<$map<&str, ValueRef<'_>>>("text")), Some(ShapeErrorKind::WrongKind));
            assert_eq!(kind($json.read_required::<$map<String, Value>>("twice")), Some(ShapeErrorKind::DuplicateKey));
            assert_eq!(kind($json.read_required::<$map<&str, Value>>("text")), Some(ShapeErrorKind::WrongKind));
        )*};
    }
    check_any!(BTreeMap, value, document);
    #[cfg(feature = "std")]
    check_any!(HashMap, value, document);
    let error = document.read_required::<BTreeMap<String, u8>>("twice").unwrap_err();
    assert_eq!(Err(error), document.get_required("twice").unwrap().get_required("b"));
}

#[test]
fn an_option_is_none_for_null_alone() {
    let text = r#"{"null":null,"even":2,"odd":3,"list":[4,null]}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    macro_rules! check {
        ($($json:expr),*) => {$(
            assert_eq!($json.read_required::<Option<Even>>("null"), Ok(None));
            assert_eq!($json.read_required("even"), Ok(Some(Even(2))));
            assert_eq!($json.read_required::<Option<Even>>("odd"), Err(NotEven::Odd(3)));
            assert_eq!($json.read_required::<Option<Even>>("none"), Err(NotEven::Shape(ShapeErrorKind::MissingKey)));
            assert_eq!($json.read_required("list"), Ok(vec![Some(Even(4)), None]));
            assert_eq!(Option::<Even>::try_from($json.get_required("null").unwrap()), Ok(None));
            assert_eq!($json.read_required::<Option<Value>>("null"), Ok(None));
            assert_eq!($json.read_required("list"), Ok(Some(json!([4, null]))));
            assert_eq!(kind($json.read_required::<Option<Value>>("none")), Some(ShapeErrorKind::MissingKey));
        )*};
    }
    check!(value, document, document.root(), value.as_object().unwrap());
    let null = Value::Null;
    // These two come from std.
    let (there, copy) = (Option::<ValueRef<'_>>::from(ValueRef::from(&null)), Option::<Value>::try_from(&null));
    assert_eq!((there, copy), (Some(ValueRef::from(&null)), Ok(None)));
    assert_eq!(Option::<Value>::from(null), Some(Value::Null));
}

#[test]
fn a_container_is_read_as_a_copy_and_a_text_is_borrowed() {
    let text = r#"{"list":[1.50,{}],"object":{"b":1,"a":2,"b":3},"text":"\u0061"}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    macro_rules! check {
        ($($json:expr),*) => {$(
            assert_eq!($json.read_required::<Array>("list").unwrap().to_string(), "[1.50,{}]");
            assert_eq!($json.read_required::<Object>("object").unwrap().to_string(), r#"{"b":1,"a":2,"b":3}"#);
            assert_eq!(kind($json.read_required::<Array>("object")), Some(ShapeErrorKind::WrongKind));
            assert_eq!(kind($json.read_required::<Object>("text")), Some(ShapeErrorKind::WrongKind));
            assert!(matches!($json.read_required("text"), Ok(Cow::Borrowed("a"))));
        )*};
    }
    check!(value, document, document.root(), value.as_object().unwrap());
}

#[test]
fn duplicates_are_the_members_after_the_first_with_a_key() {
    let text = r#"{"a":1,"b":2,"a":{"c":3,"c":4},"d":5,"b":6,"a":7}"#;
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    let object = value.as_object().unwrap();
    for members in [
        object.duplicates(),
        ObjectRef::from(object).duplicates(),
        document.root().as_object().unwrap().duplicates(),
    ] {
        let members: Vec<_> = members.map(|member| format!("{}{}", member.key(), member.value())).collect();
        assert_eq!(members, [r#"a{"c":3,"c":4}"#, "b6", "a7"]);
    }
    assert_eq!(Object::from([("a", 1), ("A", 1)]).duplicates().count(), 0);
}

#[test]
fn get_last_or_insert_with_gives_the_last_value_or_a_new_one() {
    let mut object = object();
    assert_eq!(*object.get_last_or_insert_with("three", || -> Value { panic!("the key is there") }), json!(4));
    assert_eq!(*object.get_last_or_insert_with("null", || -> Value { panic!("the key is there") }), Value::Null);
    let mut calls = 0;
    let new = object.get_last_or_insert_with("new", || {
        calls += 1;
        Array::new()
    });
    new.as_array_mut().unwrap().push(5);
    assert_eq!(calls, 1);
    assert_eq!(object.to_string(), r#"{"three":1,"one":2,"three":3,"null":null,"three":4,"new":[5]}"#);
}
