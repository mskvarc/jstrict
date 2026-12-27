//! What `json!` makes of its literals and in which order.

use std::{borrow::Cow, cell::Cell};

use jstrict::{Document, NumberBuf, Object, Str, ValueRef, json};

#[test]
fn an_integer_literal_has_the_digits_of_its_value() {
    assert_eq!(
        json!([0, -0, 7, -7, 1_000, 0x1F, 0b11, 0o17, 7_u8, -7_i8]).to_string(),
        "[0,-0,7,-7,1000,31,3,15,7,-7]"
    );
    assert_eq!(
        json!([
            170_141_183_460_469_231_731_687_303_715_884_105_727,
            340_282_366_920_938_463_463_374_607_431_768_211_455_u128
        ])
        .to_string(),
        "[170141183460469231731687303715884105727,340282366920938463463374607431768211455]"
    );
}

#[test]
fn a_float_literal_has_its_digits_and_nothing_that_json_does_not_have() {
    assert_eq!(json!([1.50, -0.0, 1e3, 2.5E-07, 1E+3, 0.100]).to_string(), "[1.50,-0.0,1e3,2.5E-07,1E+3,0.100]");
    assert_eq!(json!([1_0.5_0f64, 7f64, 2., 007.5, 00.5]).to_string(), "[10.50,7,2,7.5,0.5]");
}

#[test]
fn the_other_literals_and_expressions_are_what_they_say() {
    let (id, on, name) = (7_u32, true, "a");
    assert_eq!(json!([null, true, false, "a\"", 'b']).to_string(), r#"[null,true,false,"a\"","b"]"#);
    assert_eq!(
        json!([id, on, name, id + 1, &id, &on, &name, &'b']).to_string(),
        r#"[7,true,"a",8,7,true,"a","b"]"#
    );
    // Each stands behind one reference and behind two.
    macro_rules! behind {
        ($($value:expr => $text:literal),* $(,)?) => {$(
            let there = &$value;
            assert_eq!(json!([there, &there]).to_string(), concat!("[", $text, ",", $text, "]"));
        )*};
    }
    let document = Document::parse(r#"{"list":[1.50],"object":{"a":null}}"#).unwrap();
    let part = |key| document.get_required(key).unwrap();
    let list = json!([1]);
    behind! {
        *"a" => r#""a""#, "a" => r#""a""#, String::from("a") => r#""a""#, Box::<str>::from("a") => r#""a""#,
        Cow::Borrowed("a") => r#""a""#, Str::from("a") => r#""a""#, 'b' => r#""b""#, false => "false",
        1_i8 => "1", 2_i16 => "2", 3_i32 => "3", 4_i64 => "4", 5_i128 => "5", 6_isize => "6",
        1_u8 => "1", 2_u16 => "2", 3_u32 => "3", 4_u64 => "4", 5_u128 => "5", 6_usize => "6",
        NumberBuf::from(7) => "7", *NumberBuf::from(8) => "8", json!([1.50]) => "[1.50]", Object::new() => "{}",
        *list.as_array().unwrap() => "[1]", document => r#"{"list":[1.50],"object":{"a":null}}"#,
        part("list") => "[1.50]", part("list").as_array().unwrap() => "[1.50]", part("object").as_object().unwrap() => r#"{"a":null}"#,
    }
}

#[test]
fn an_option_is_null_or_what_is_in_it() {
    let (name, no_name) = (Some(String::from("a")), None::<String>);
    let (id, no_id, part) = (Some(7_u32), None::<u32>, Some(json!([1])));
    assert_eq!(
        json!([&name, &no_name, name.as_deref(), name.as_ref(), id, &id, no_id, &part, Some(&id), {"a": part}]).to_string(),
        r#"["a",null,"a","a",7,7,null,[1],7,{"a":[1]}]"#
    );
    let (text, there) = (Some(Cow::Borrowed("c")), name.as_ref());
    assert_eq!(json!([&text, &&text, &there, &&no_id]).to_string(), r#"["c","c","a",null]"#);
    assert_eq!(json!([name, no_name, Some(None::<bool>)]).to_string(), r#"["a",null,null]"#);
}

#[test]
fn a_reference_to_a_list_is_an_array_of_copies() {
    let (tags, ids) = (vec![String::from("a"), String::from("b")], [3_u8, 1, 2]);
    let (parts, none) = ([json!([1.50]), json!(null)], Vec::<bool>::new());
    assert_eq!(
        json!({"tags": &tags, "ids": &ids[..], "slice": &ids[1..], "parts": &parts[..], "none": &none}).to_string(),
        r#"{"tags":["a","b"],"ids":[3,1,2],"slice":[1,2],"parts":[[1.50],null],"none":[]}"#
    );
    let (rows, last) = (vec![vec![Some(1)], vec![None, Some(2)]], Some(&tags));
    assert_eq!(json!([&rows, last]).to_string(), r#"[[[1],[null,2]],["a","b"]]"#);
    let (chosen, texts) = (
        tags.iter().filter(|tag| *tag != "a").collect::<Vec<_>>(),
        [Cow::Borrowed("c"), Cow::Owned("d".into())],
    );
    let (halves, both) = (ids.chunks(2).collect::<Vec<_>>(), vec![&tags, &tags]);
    assert_eq!(
        json!([&chosen, &&chosen, &texts[..], &halves, &both]).to_string(),
        r#"[["b"],["b"],["c","d"],[[3,1],[2]],[["a","b"],["a","b"]]]"#
    );
    let (names, letters) = (vec!["a", "b"], ['a', 'b']);
    let (name, letter): (Vec<_>, Vec<_>) = (names.iter().filter(|name| **name != "a").collect(), letters.iter().collect());
    assert_eq!(json!([&name, &letter]).to_string(), r#"[["b"],["a","b"]]"#);
    let (mixed, above) = (json!([1, "a"]), ids.iter().filter(|id| **id > 1).collect::<Vec<_>>());
    let parts: Vec<ValueRef<'_>> = Vec::try_from(&mixed).unwrap();
    assert_eq!(json!([&parts, parts, &above]).to_string(), r#"[[1,"a"],[1,"a"],[3,2]]"#);
}

#[test]
fn everything_is_evaluated_once_and_in_order() {
    let step = Cell::new(0);
    let next = || {
        step.set(step.get() + 1);
        step.get()
    };
    let key = || format!("k{}", next());
    let value = json!({
        (key()): next(),
        (key()): [next(), next(), {(key()): next()}, null],
        "k": -next(),
        (key()): (next()),
        "k": 0,
    });
    assert_eq!(value.to_string(), r#"{"k1":2,"k3":[4,5,{"k6":7},null],"k":-8,"k9":10,"k":0}"#);
    // Each of these has only values of one token tree, which the macro takes all at once.
    assert_eq!(json!([(next()), [(next())], (next())]).to_string(), "[11,[12],13]");
    assert_eq!(json!({(key()): (next()), (key()): (next())}).to_string(), r#"{"k14":15,"k16":17}"#);
}
