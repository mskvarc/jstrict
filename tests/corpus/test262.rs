//! The tests of ECMA-262 for `JSON` and for `Number.prototype.toString`.
//!
//! They are programs in JavaScript. The assertions about texts and numbers are translated here by hand. [`LEFT_OUT`]
//! says why the other assertions of the same files are not, and [`OTHERS`] says it for the files without any. The last
//! test counts the assertions of each file, so none is left out without a word.

use std::{collections::HashMap, fs};

use jstrict_oracles::{
    float_text,
    layout::{self, Layout},
    reference,
    subject::SUBJECT,
};

use crate::{
    files::{below, fetched},
    verdicts::accepts,
};

/// The files of both directories.
const FILES: usize = 256;

/// The texts that a case passes to `JSON.parse`, with the text of the value, or `None` for a `SyntaxError`.
#[rustfmt::skip]
const PARSED: [(&str, &str, Option<&str>); 65] = [
    ("15.12.1.1-0-1", "12\t\r\n 34", None),
    ("15.12.1.1-0-2", "\u{b}1234", None),
    ("15.12.1.1-0-3", "\u{c}1234", None),
    ("15.12.1.1-0-4", "\u{a0}1234", None),
    ("15.12.1.1-0-5", "\u{200b}1234", None),
    ("15.12.1.1-0-6", "\u{feff}1234", None),
    ("15.12.1.1-0-8", "\u{2028}\u{2029}1234", None),
    ("15.12.1.1-0-9", "\t\r \n{\t\r \n\"property\"\t\r \n:\t\r \n{\t\r \n}\t\r \n,\t\r \n\"prop2\"\t\r \n:\t\r \n[\t\r \ntrue\t\r \n,\t\r \nnull\t\r \n,123.456\t\r \n]\t\r \n}\t\r \n", Some(r#"{"property":{},"prop2":[true,null,123.456]}"#)),
    ("15.12.1.1-g1-1", "\t1234", Some("1234")),
    ("15.12.1.1-g1-1", "12\t34", None),
    ("15.12.1.1-g1-2", "\r1234", Some("1234")),
    ("15.12.1.1-g1-2", "12\r34", None),
    ("15.12.1.1-g1-3", "\n1234", Some("1234")),
    ("15.12.1.1-g1-3", "12\n34", None),
    ("15.12.1.1-g1-4", " 1234", Some("1234")),
    ("15.12.1.1-g1-4", "12 34", None),
    ("15.12.1.1-g2-1", r#""abc""#, Some(r#""abc""#)),
    ("15.12.1.1-g2-2", "'abc'", None),
    ("15.12.1.1-g2-3", r"\u0022abc\u0022", None),
    ("15.12.1.1-g2-4", "\"abc'", None),
    ("15.12.1.1-g2-5", r#""""#, Some(r#""""#)),
    ("15.12.1.1-g4-1", "\"\0\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\"", None),
    ("15.12.1.1-g4-2", "\"\u{8}\t\n\u{b}\u{c}\r\u{e}\u{f}\"", None),
    ("15.12.1.1-g4-3", "\"\u{10}\u{11}\u{12}\u{13}\u{14}\u{15}\u{16}\u{17}\"", None),
    ("15.12.1.1-g4-4", "\"\u{18}\u{19}\u{1a}\u{1b}\u{1c}\u{1d}\u{1e}\u{1f}\"", None),
    ("15.12.1.1-g5-1", r#""\u0058""#, Some(r#""X""#)),
    ("15.12.1.1-g5-2", r#""\u005""#, None),
    ("15.12.1.1-g5-3", r#""\u0X50""#, None),
    ("15.12.1.1-g6-1", r#""\/""#, Some(r#""/""#)),
    ("15.12.1.1-g6-2", r#""\\""#, Some(r#""\\""#)),
    ("15.12.1.1-g6-3", r#""\b""#, Some(r#""\b""#)),
    ("15.12.1.1-g6-4", r#""\f""#, Some(r#""\f""#)),
    ("15.12.1.1-g6-5", r#""\n""#, Some(r#""\n""#)),
    ("15.12.1.1-g6-6", r#""\r""#, Some(r#""\r""#)),
    ("15.12.1.1-g6-7", r#""\t""#, Some(r#""\t""#)),
    ("S15.12.2_A1", r#"{"__proto__":[]}"#, Some(r#"{"__proto__":[]}"#)),
    ("duplicate-proto", r#"{ "__proto__": 1, "__proto__": 2 }"#, Some(r#"{"__proto__":1,"__proto__":2}"#)),
    ("invalid-whitespace", "\u{1680}1", None),
    ("invalid-whitespace", "\u{180e}1", None),
    ("invalid-whitespace", "\u{2000}1", None),
    ("invalid-whitespace", "\u{2001}1", None),
    ("invalid-whitespace", "\u{2002}1", None),
    ("invalid-whitespace", "\u{2003}1", None),
    ("invalid-whitespace", "\u{2004}1", None),
    ("invalid-whitespace", "\u{2005}1", None),
    ("invalid-whitespace", "\u{2006}1", None),
    ("invalid-whitespace", "\u{2007}1", None),
    ("invalid-whitespace", "\u{2008}1", None),
    ("invalid-whitespace", "\u{2009}1", None),
    ("invalid-whitespace", "\u{200a}1", None),
    ("invalid-whitespace", "\u{202f}1", None),
    ("invalid-whitespace", "\u{205f}1", None),
    ("invalid-whitespace", "\u{3000}1", None),
    ("text-negative-zero", "-0", Some("-0")),
    ("text-negative-zero", " \n-0", Some("-0")),
    ("text-negative-zero", "-0  \t", Some("-0")),
    ("text-negative-zero", "\n\t -0\n   ", Some("-0")),
    // JavaScript turns the number -0 into the text 0 before it reads it, and nothing at all into `undefined`.
    ("text-negative-zero", "0", Some("0")),
    ("text-non-string-primitive", "undefined", None),
    ("text-non-string-primitive", "undefined", None),
    ("text-non-string-primitive", "null", Some("null")),
    ("text-non-string-primitive", "false", Some("false")),
    ("text-non-string-primitive", "true", Some("true")),
    ("text-non-string-primitive", "0", Some("0")),
    ("text-non-string-primitive", "3.14", Some("3.14")),
];

/// The texts of the cases that put each control character at `*`. All are a `SyntaxError`.
#[rustfmt::skip]
const WITH_CONTROL_CHARACTERS: [(&str, &str); 10] = [
    ("15.12.2-2-1", r#"{ "*" : "John" } "#),
    ("15.12.2-2-2", r#"{ "*"name : "John" } "#),
    ("15.12.2-2-3", r#"{name"*" : "John" } "#),
    ("15.12.2-2-4", r#"{"*"name"*" : "John" } "#),
    ("15.12.2-2-5", r#"{ na"*"me : "John" } "#),
    ("15.12.2-2-6", r#"{ "name" : "*" } "#),
    ("15.12.2-2-7", r#"{ "name" : "*"John } "#),
    ("15.12.2-2-8", r#"{ "name" : John"*" } "#),
    ("15.12.2-2-9", r#"{ "name" : "*"John"*" } "#),
    ("15.12.2-2-10", r#"{ "name" : Jo"*"hn } "#),
];

/// The texts of the cases of `JSON.stringify` that JSON can say, compact and with an indent of two spaces.
#[rustfmt::skip]
const WRITTEN: [(&str, &str, Layout); 9] = [
    ("value-primitive-top-level", "null", Layout::Compact),
    ("value-primitive-top-level", "true", Layout::Compact),
    ("value-primitive-top-level", "false", Layout::Compact),
    ("value-primitive-top-level", r#""str""#, Layout::Compact),
    ("value-primitive-top-level", "123", Layout::Compact),
    ("value-string-escape-unicode", "\"\u{1d306}\"", Layout::Compact),
    ("value-string-escape-unicode", "\"\u{1d306}\u{1d306}\"", Layout::Compact),
    ("space-string", r#"{"a1":{"b1":[1,2,3,4],"b2":{"c1":1,"c2":2}},"a2":"a2"}"#, Layout::Compact),
    ("space-string", "{\n  \"a1\": {\n    \"b1\": [\n      1,\n      2,\n      3,\n      4\n    ],\n    \"b2\": {\n      \"c1\": 1,\n      \"c2\": 2\n    }\n  },\n  \"a2\": \"a2\"\n}", Layout::Indented),
];

/// The escapes of `value-string-escape-ascii`, in the order of the file.
#[rustfmt::skip]
const ESCAPES: [&str; 34] = [
    r#"\""#, r"\\", r"\u0000", r"\u0001", r"\u0002", r"\u0003", r"\u0004", r"\u0005", r"\u0006", r"\u0007", r"\b", r"\t",
    r"\n", r"\u000b", r"\f", r"\r", r"\u000e", r"\u000f", r"\u0010", r"\u0011", r"\u0012", r"\u0013", r"\u0014", r"\u0015",
    r"\u0016", r"\u0017", r"\u0018", r"\u0019", r"\u001a", r"\u001b", r"\u001c", r"\u001d", r"\u001e", r"\u001f",
];

/// The cases with a negative zero, which `JSON.stringify` and RFC 8785 write as `0`: a text and its canonical form.
#[rustfmt::skip]
const NEGATIVE_ZEROS: [(&str, &str); 3] = [
    ("-0", "0"),
    (r#"["-0",0,-0]"#, r#"["-0",0,0]"#),
    (r#"{"key":-0}"#, r#"{"key":0}"#),
];

/// Numbers with their texts, or `None` where JSON has none.
type Numbers = &'static [(f64, Option<&'static str>)];

/// The numbers in the cases of `Number.prototype.toString`, in the order of the assertions. The first two are the
/// prototype and a `Number` without an argument.
#[rustfmt::skip]
const OBJECTS: Numbers = &[
    (0.0, Some("0")), (0.0, Some("0")), (0.0, Some("0")), (-1.0, Some("-1")), (1.0, Some("1")),
    (f64::NAN, None), (f64::INFINITY, None), (f64::NEG_INFINITY, None),
];

/// The same for the cases with number literals.
const LITERALS: Numbers = &[(0.0, Some("0")), (1.0, Some("1")), (f64::NAN, None), (f64::INFINITY, None)];

/// The cases of `Number.prototype.toString` for radix 10.
const NUMBERS: [(&str, Numbers); 5] = [
    ("S15.7.4.2_A1_T01", OBJECTS),
    ("S15.7.4.2_A1_T02", OBJECTS),
    ("S15.7.4.2_A1_T03", OBJECTS),
    ("numeric-literal-tostring-default-radix", LITERALS),
    ("numeric-literal-tostring-radix-10", LITERALS),
];

/// The numbers in the file `value-number.js`, which is read, because it is a table. Each has [`FORMS`].
const NUMBER_TABLE: (&str, usize) = ("JSON/stringify/value-number", 69);

/// The texts that `value-number.js` puts each number into, at `*`.
const FORMS: [&str; 5] = ["*", "[*]", "[*,*]", r#"{"key":*}"#, r#"{"a":[*],"b":{"c":*}}"#];

/// The assertions of translated files that are not translated: the file, how many there are, and what they are about.
#[rustfmt::skip]
const LEFT_OUT: [(&str, usize, &str); 4] = [
    ("JSON/parse/S15.12.2_A1", 1, "the prototype of an object, which JSON does not have"),
    ("JSON/parse/text-non-string-primitive", 1, "a `Symbol`, which is no text"),
    ("JSON/stringify/value-primitive-top-level", 1, "`undefined`, which JSON does not have"),
    ("JSON/stringify/value-string-escape-unicode", 10, "strings with half of a surrogate pair, which no Rust string can hold and no JSON text of jstrict can name"),
];

/// The object and the functions themselves, and how they are called.
const FUNCTION: &str = "is about an object or a function of JavaScript";

/// Functions that a caller passes in.
const CALLBACK: &str = "is about a function or a list that a caller passes to change what is read or written";

/// Values that `JSON.stringify` turns into JSON by rules of its own.
const FOREIGN: &str = "is about a value that JSON does not have";

/// Texts of numbers that JSON does not use.
const RADIX: &str = "is about a radix other than 10";

/// The files that are not translated: how their names start, how many there are, and what they are about.
#[rustfmt::skip]
const OTHERS: [(&str, usize, &str); 42] = [
    ("JSON/15.12-0-", 4, FUNCTION),
    ("JSON/Symbol.toStringTag", 1, FUNCTION),
    ("JSON/prop-desc", 1, FUNCTION),
    ("JSON/isRawJSON/", 6, "is about an object that holds JSON text"),
    ("JSON/rawJSON/", 10, "is about an object that holds JSON text"),
    ("JSON/parse/builtin", 1, FUNCTION),
    ("JSON/parse/length", 1, FUNCTION),
    ("JSON/parse/name", 1, FUNCTION),
    ("JSON/parse/not-a-constructor", 1, FUNCTION),
    ("JSON/parse/prop-desc", 1, FUNCTION),
    ("JSON/parse/reviver-", 22, CALLBACK),
    ("JSON/parse/revived-", 2, CALLBACK),
    ("JSON/parse/text-object", 2, "is about an object that turns itself into a text"),
    ("JSON/stringify/builtin", 1, FUNCTION),
    ("JSON/stringify/length", 1, FUNCTION),
    ("JSON/stringify/name", 1, FUNCTION),
    ("JSON/stringify/not-a-constructor", 1, FUNCTION),
    ("JSON/stringify/prop-desc", 1, FUNCTION),
    ("JSON/stringify/property-order", 1, "is about the order in which JavaScript lists the properties of an object"),
    ("JSON/stringify/replacer-", 22, CALLBACK),
    ("JSON/stringify/space-number", 4, "is about an indent of a rounded or clamped number of spaces"),
    ("JSON/stringify/space-string-", 2, "is about an indent of any characters"),
    ("JSON/stringify/space-wrong-type", 1, FOREIGN),
    ("JSON/stringify/value-array-", 4, FOREIGN),
    ("JSON/stringify/value-bigint", 6, FOREIGN),
    ("JSON/stringify/value-boolean-object", 1, FOREIGN),
    ("JSON/stringify/value-function", 1, FOREIGN),
    ("JSON/stringify/value-number-non-finite", 1, FOREIGN),
    ("JSON/stringify/value-number-object", 1, FOREIGN),
    ("JSON/stringify/value-object-", 4, FOREIGN),
    ("JSON/stringify/value-string-object", 1, FOREIGN),
    ("JSON/stringify/value-symbol", 1, FOREIGN),
    ("JSON/stringify/value-tojson-", 6, FOREIGN),
    ("Number/prototype/toString/S15.7.4.2_A2_", 34, RADIX),
    ("Number/prototype/toString/S15.7.4.2_A3_", 4, RADIX),
    ("Number/prototype/toString/S15.7.4.2_A4_", 5, FUNCTION),
    ("Number/prototype/toString/a-z", 1, RADIX),
    ("Number/prototype/toString/length", 1, FUNCTION),
    ("Number/prototype/toString/name", 1, FUNCTION),
    ("Number/prototype/toString/not-a-constructor", 1, FUNCTION),
    ("Number/prototype/toString/numeric-literal-tostring-radix-", 37, RADIX),
    ("Number/prototype/toString/prop-desc", 1, FUNCTION),
];

#[test]
fn a_text_is_read_or_refused_as_the_suite_says() {
    for (case, text, value) in PARSED {
        assert_eq!((SUBJECT.parser.write)(text.as_bytes(), Layout::Compact).as_deref(), value, "{case}: {text:?}");
    }
    for (case, text) in WITH_CONTROL_CHARACTERS {
        for control in '\0'..' ' {
            assert!(!accepts(text.replace('*', &control.to_string()).as_bytes()), "{case} accepts {control:?}");
        }
    }
}

#[test]
fn a_value_is_written_as_the_suite_says() {
    for (case, text, layout) in WRITTEN {
        assert_is_written(case, text, layout);
    }
    let escapes = ESCAPES.concat();
    let reversed: String = ESCAPES.iter().rev().copied().collect();
    let text = format!(r#"{{"name{escapes}{reversed}":"{reversed}{escapes}value"}}"#);
    assert_is_written("value-string-escape-ascii", &text, Layout::Compact);
    for escape in ESCAPES {
        assert_eq!(text.matches(escape).count(), 4, "{escape}");
    }
}

/// Fails if the reference or jstrict writes the value of `text` in another way.
fn assert_is_written(case: &str, text: &str, layout: Layout) {
    let expected = reference::read(text.as_bytes());
    assert_eq!(layout::write(&expected.as_ref().unwrap().events, layout).as_deref(), Some(text), "{case}");
    assert_eq!(SUBJECT.parser.unexplained(text.as_bytes(), &expected), [], "{case}");
}

#[test]
fn a_number_has_the_text_that_the_suite_says() {
    for (case, numbers) in NUMBERS {
        for &(value, text) in numbers {
            assert_eq!(
                (float_text::double(value).as_deref(), (SUBJECT.write_double)(value).as_deref()),
                (text, text),
                "{case}"
            );
        }
    }
    for (text, canonical) in NEGATIVE_ZEROS {
        assert_eq!((SUBJECT.canonical)(text.as_bytes()).as_deref(), Some(canonical));
    }
    let Some(directory) = fetched("test262-json/test/built-ins") else { return };
    let (file, cases) = NUMBER_TABLE;
    let table = fs::read_to_string(directory.join(file).with_extension("js")).unwrap();
    let rows: Vec<_> = table
        .lines()
        .filter_map(|line| line.strip_prefix("  [")?.strip_suffix("\"],")?.split_once(", \""))
        .collect();
    assert_eq!(rows.len(), cases);
    for (literal, text) in rows {
        // One of the literals is a sum.
        let value: f64 = literal.split(" + ").map(|term| term.parse::<f64>().unwrap()).sum();
        assert_eq!(
            (float_text::double(value).as_deref(), (SUBJECT.write_double)(value).as_deref()),
            (Some(text), Some(text)),
            "{literal}"
        );
        for form in FORMS.map(|form| form.replace('*', text)) {
            assert_eq!((SUBJECT.canonical)(form.as_bytes()), Some(form));
        }
    }
}

/// How many assertions of each file are translated.
fn translated() -> HashMap<String, usize> {
    let parsed = PARSED.map(|(case, ..)| (format!("JSON/parse/{case}"), 1));
    let with_control = WITH_CONTROL_CHARACTERS.map(|(case, _)| (format!("JSON/parse/{case}"), 1));
    let written = WRITTEN.map(|(case, ..)| (format!("JSON/stringify/{case}"), 1));
    let numbers = NUMBERS.map(|(case, numbers)| (format!("Number/prototype/toString/{case}"), numbers.len()));
    let whole = [
        ("JSON/stringify/value-string-escape-ascii".to_owned(), 2),
        ("JSON/stringify/value-number-negative-zero".to_owned(), NEGATIVE_ZEROS.len()),
        (NUMBER_TABLE.0.to_owned(), FORMS.len()),
    ];
    let mut translated = HashMap::new();
    for (file, assertions) in parsed.into_iter().chain(with_control).chain(written).chain(numbers).chain(whole) {
        *translated.entry(file).or_default() += assertions;
    }
    translated
}

/// The assertions of a program, without the description at its start. One that has none asserts that it does not throw.
fn assertions(program: &str) -> usize {
    let code = program.split_once("---*/").map_or(program, |(_, code)| code);
    (code.matches("assert.").count() + code.matches("assert(").count()).max(1)
}

#[test]
fn every_assertion_is_translated_or_has_a_reason_why_not() {
    let Some(directory) = fetched("test262-json/test/built-ins") else { return };
    let files = below(&directory).unwrap();
    assert_eq!(files.len(), FILES);
    let mut translated = translated();
    let mut others = OTHERS.map(|(start, _, reason)| (start, 0, reason));
    for file in &files {
        let name = file.name.strip_suffix(".js").unwrap();
        if let Some(count) = translated.remove(name) {
            let left_out: usize = LEFT_OUT.iter().filter(|(file, ..)| *file == name).map(|(_, count, _)| count).sum();
            assert_eq!(count + left_out, assertions(str::from_utf8(&file.text).unwrap()), "{name}");
            continue;
        }
        match others
            .iter_mut()
            .filter(|(start, ..)| name.starts_with(start))
            .collect::<Vec<_>>()
            .as_mut_slice()
        {
            [(_, count, _)] => *count += 1,
            entries => panic!("{name} is not translated and has {} entries in the list", entries.len()),
        }
    }
    assert!(translated.is_empty(), "these files do not exist: {translated:?}");
    assert_eq!(others, OTHERS);
}
