//! Every type of JSON in the crate, and values of any depth.

use std::{
    fmt::{Debug, Display},
    thread,
};

use jstrict::{Array, Document, Format, Object, ParseError, Value, ValueRef, json};

/// One value of each kind, with its compact and its indented text.
const KINDS: [(&str, &str); 9] = [
    ("null", "null"),
    ("true", "true"),
    ("false", "false"),
    ("-1.50E+3", "-1.50E+3"),
    (r#""a\"\u0001""#, r#""a\"\u0001""#),
    ("[]", "[]"),
    ("{}", "{}"),
    (r#"[1,[],{"a":{}}]"#, "[\n  1,\n  [],\n  {\n    \"a\": {}\n  }\n]"),
    (
        r#"{"a":[null,"b"],"a":{"c":2}}"#,
        "{\n  \"a\": [\n    null,\n    \"b\"\n  ],\n  \"a\": {\n    \"c\": 2\n  }\n}",
    ),
];

/// `Display` and `Debug` give the two texts.
fn assert_texts(json: &(impl Display + Debug), compact: &str, indented: &str) {
    assert_eq!([json.to_string(), format!("{json:?}")], [compact, compact]);
    assert_eq!([format!("{json:#}"), format!("{json:#?}")], [indented, indented]);
}

#[test]
fn every_type_is_written_alike_by_display_and_debug() -> Result<(), ParseError> {
    for (compact, indented) in KINDS {
        let (document, value) = (Document::parse(compact)?, Value::parse(compact)?);
        assert_texts(&document, compact, indented);
        assert_texts(&value, compact, indented);
        for json in [document.root(), ValueRef::from(&value)] {
            assert_texts(&json, compact, indented);
            if let Some(array) = json.as_array() {
                assert_texts(&array, compact, indented);
                assert_texts(&array.iter().collect::<Array>(), compact, indented);
            }
            if let Some(object) = json.as_object() {
                assert_texts(&object, compact, indented);
                assert_texts(&object.iter().collect::<Object>(), compact, indented);
            }
        }
        // `{:#}` reads the source of this document, which is not compact, and `{}` too.
        assert_texts(&Document::parse(indented)?, compact, indented);
    }
    Ok(())
}

#[test]
fn an_indent_can_have_any_width() {
    let value = json!({"a": [{}, 1]});
    for width in [0, 1, 2, 7, 8, 31, 32, 33, 255] {
        for (format, with) in [(Format::pretty().indent_spaces(width), " "), (Format::pretty().indent_tabs(width), "\t")] {
            let (one, two) = (with.repeat(width.into()), with.repeat(2 * usize::from(width)));
            let expected = format!("{{\n{one}\"a\": [\n{two}{{}},\n{two}1\n{one}]\n}}");
            assert_eq!(value.format(&format).to_string(), expected, "{format:?}");
        }
    }
}

#[test]
fn a_value_of_any_depth_is_written_without_recursion() {
    const LEVELS: usize = 100_000;
    let work = || {
        for (open, close) in [("[", "]"), (r#"{"a":"#, "}"), (r#"[0,{"a":0,"b":"#, r#","a":1},2]"#)] {
            let text = open.repeat(LEVELS) + "[]" + &close.repeat(LEVELS);
            let value = Value::parse(&text).unwrap();
            assert!(value.to_string() == text && format!("{value:?}") == text);
            // The space in front of the last bracket keeps the document from being copied.
            let mut spaced = text.clone();
            spaced.insert(text.len() - 1, ' ');
            assert_eq!(Document::parse(&spaced).unwrap().to_string(), text);
        }
        // Indented text grows with the depth of each line, so this value is not as deep.
        let text = "[".repeat(1_000) + &"]".repeat(1_000);
        let indented = format!("{:#}", Value::parse(&text).unwrap());
        let indents = indented.lines().map(|line| line.len() - line.trim_start().len());
        assert!(indents.eq((0..1_000).chain((0..999).rev()).map(|level| 2 * level)));
        assert_eq!(indented.split_whitespace().collect::<String>(), text);
    };
    thread::Builder::new().stack_size(128 * 1024).spawn(work).unwrap().join().unwrap();
}

#[test]
fn a_member_is_shown_as_its_key_and_its_value() -> Result<(), ParseError> {
    for source in [Document::parse(r#"{"a\"": [1]}"#)?.to_string(), r#"{ "a\"" : [ 1 ] }"#.to_owned()] {
        let (document, value) = (Document::parse(&source)?, Value::parse(&source)?);
        for object in [document.root(), ValueRef::from(&value)] {
            let member = object.as_object().and_then(|object| object.members().next());
            let shown = member.map(|member| [format!("{member:?}"), format!("{member:#?}")]);
            assert_eq!(shown, Some([r#""a\"": [1]"#, "\"a\\\"\": [\n  1\n]"].map(str::to_owned)));
        }
    }
    Ok(())
}
