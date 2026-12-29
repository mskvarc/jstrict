use crate::{
    document::Document,
    parse::{ParseErrorKind, ParseOptions, Reader, Token, limits::Limits, read, reader::ReaderText},
    raw_value::RawValue,
    value_ref::{ValueRef, View},
};
use alloc::{borrow::Cow, format, string::String, vec, vec::Vec};

/// Texts with every token, every kind of fault, and whitespace in every place.
const TEXTS: [&str; 46] = [
    "null",
    " true ",
    "\n-0.5e+10\t",
    r#""a\u00e9\n""#,
    "[]",
    "{}",
    "[ ]",
    "{ }",
    r#"[1,"a",[true,false,null],{"k":{"k":[]}}]"#,
    r#" { "a" : [ 1 , { } ] , "b\t" : "\ud83d\ude00" , "" : null } "#,
    r#"{"a":1,"b":{"a":2,"b":3},"c":[{"a":4},{"a":5}]}"#,
    r#"{"a":1,"b":2,"a":3}"#,
    r#"{"a":{"b":1,"\u0062":2},"a":3}"#,
    r#"[{"a":1,"a""#,
    "",
    "  ",
    "[",
    "[1",
    "[1,",
    "[1,]",
    "[,1]",
    "[1 2]",
    "[1}",
    "{",
    "{\"a",
    "{\"a\"",
    "{\"a\":",
    "{\"a\":1",
    "{\"a\":1,",
    "{\"a\":1,}",
    "{\"a\" 1}",
    "{a:1}",
    "{\"a\":1]",
    "]",
    "1 2",
    "[] x",
    "01",
    "-",
    "1.",
    "1e",
    "tru",
    "[nul]",
    "\"\t\"",
    r#""\x""#,
    r#"["\ud83d"]"#,
    "[\0]",
];

/// Adds the tokens of `value` as a document has them.
fn add_tokens<'a>(value: ValueRef<'a>, tokens: &mut Vec<Token<'a>>) {
    match value.view() {
        View::Null => tokens.push(Token::Null),
        View::Bool(bool) => tokens.push(Token::Bool(bool)),
        View::Number(number) => tokens.push(Token::Number(number)),
        View::String(string) => tokens.push(Token::String(string.into())),
        View::Array(items) => {
            tokens.push(Token::StartArray);
            items.iter().for_each(|item| add_tokens(item, tokens));
            tokens.push(Token::EndArray);
        }
        View::Object(members) => {
            tokens.push(Token::StartObject);
            for (key, value) in members {
                tokens.push(Token::Key(key.into()));
                add_tokens(value, tokens);
            }
            tokens.push(Token::EndObject);
        }
    }
}

/// Every combination of the options, with small limits.
fn all_options() -> Vec<ParseOptions> {
    let mut all = vec![ParseOptions::new()];
    for limit in 0..5 {
        all.push(ParseOptions::new().max_depth(limit));
        all.push(ParseOptions::new().max_values(limit));
        all.push(ParseOptions::new().max_values(limit).max_depth(2).reject_duplicate_keys());
    }
    all.push(ParseOptions::new().reject_duplicate_keys());
    all
}

/// Asserts that a reader gives the tokens or the error of a parse with the same options.
fn reads_like_a_document(options: &ParseOptions, bytes: &[u8]) {
    let read: Result<Vec<_>, _> = options.reader_from_bytes(bytes).collect();
    match options.parse_document(bytes) {
        Ok(document) => {
            let mut expected = Vec::new();
            add_tokens(document.root(), &mut expected);
            assert_eq!(read, Ok(expected), "{}", bytes.escape_ascii());
        }
        Err(error) => assert_eq!(read, Err(error), "{} with {options:?}", bytes.escape_ascii()),
    }
}

#[test]
fn a_reader_gives_the_tokens_or_the_error_of_a_parse() {
    for options in all_options() {
        for text in TEXTS {
            reads_like_a_document(&options, text.as_bytes());
        }
    }
}

/// The filler moves each fault and each end through the length of a short text and past it.
#[test]
fn a_text_of_any_length_is_read_like_a_parse() {
    let options = [ParseOptions::new(), ParseOptions::new().reject_duplicate_keys()];
    let lengths = (0..200).step_by(if cfg!(miri) { 97 } else { 1 });
    for length in lengths {
        for text in TEXTS {
            for filled in [format!("{}{text}", " ".repeat(length)), format!("[\"{}\",{text}", "x".repeat(length))] {
                for options in &options {
                    reads_like_a_document(options, filled.as_bytes());
                }
            }
        }
    }
}

#[test]
fn bytes_that_are_not_utf8_are_an_error_where_they_are() {
    for bytes in [
        &b"\xff"[..],
        b"[1,\xff]",
        b"[1, 2\xff",
        b"[1,,\xff]",
        b"{\"a\":1,\"a\":\"\xc3\"}",
        b"[] \xf0\x9f",
        b"1\xe2\x82",
    ] {
        for options in all_options() {
            reads_like_a_document(&options, bytes);
        }
    }
}

/// With a comparison with each key, this would take minutes. The index has to find a key that isn't the first, and to
/// forget the keys of an object that has ended.
#[test]
fn duplicate_keys_are_found_in_objects_of_every_size() {
    let options = ParseOptions::new().reject_duplicate_keys();
    let count = if cfg!(miri) { 40 } else { 50_000 };
    for count in (0..40).step_by(if cfg!(miri) { 7 } else { 1 }).chain([count]) {
        let members = (0..count).map(|key| format!("\"k{key}\":{{\"k{key}\":0}}")).collect::<Vec<_>>().join(",");
        reads_like_a_document(&options, format!("[{{{members}}},{{{members}}}]").as_bytes());
        if count > 0 {
            for key in [0, count / 2, count - 1] {
                reads_like_a_document(&options, format!("[{{{members}}},{{{members},\"k{key}\":1}}]").as_bytes());
            }
        }
    }
}

/// A short text is in the reader itself, so its copy moves with it.
#[test]
fn a_reader_can_move_between_two_tokens() {
    for text in [r#"{"a":["b\n",1.50]}"#.into(), format!("{{\"a\":[\"b\\n\",1.50]}}{}", " ".repeat(500))] {
        let expected: Result<Vec<_>, _> = Reader::new(&text).collect();
        let mut readers = vec![Reader::new(&text)];
        let mut tokens = Vec::new();
        while let Some(mut reader) = readers.pop() {
            let Some(token) = reader.next() else {
                break;
            };
            tokens.push(token.unwrap());
            // The new list is somewhere else than the old one.
            readers = Vec::with_capacity(tokens.len() + 7);
            readers.push(reader);
        }
        assert_eq!(Ok(tokens), expected);
    }
}

/// A reader of `text` that has returned the first `count` tokens.
fn reader_behind(text: &str, count: usize) -> Reader<'_> {
    let mut reader = Reader::new(text);
    assert_eq!(reader.by_ref().take(count).count(), count);
    reader
}

/// After each token, another reader takes the value that belongs to it, and the document says what that is.
#[test]
fn the_raw_value_is_the_one_that_the_last_token_belongs_to() {
    let text = r#" { "a" : [ 1 , { "x\n" : "\u0041" } ] , "b\t" : -0.50 , "" : [ ] } "#;
    let document = Document::parse(text).unwrap();
    let at = |start: usize| document.walk().find(|value| value.span().is_some_and(|span| span.start() == start)).unwrap();
    let mut reader = Reader::new(text);
    assert_eq!(Reader::new(text).read_raw().map(RawValue::as_str), Ok(document.root().source().unwrap()));
    let (mut open, mut count) = (Vec::new(), 0);
    while let Some(token) = reader.next() {
        let start = reader.span().start();
        let expected = match token.unwrap() {
            Token::Key(_) => {
                let member = |value: ValueRef<'_>| {
                    let members = value.as_object()?.members();
                    members
                        .filter(|member| member.key_span().unwrap().start() == start)
                        .map(|member| member.value().span().unwrap())
                        .next()
                };
                at(document.walk().find_map(member).unwrap().start())
            }
            Token::StartArray | Token::StartObject => {
                open.push(start);
                at(start)
            }
            Token::EndArray | Token::EndObject => at(open.pop().unwrap()),
            Token::Null | Token::Bool(_) | Token::Number(_) | Token::String(_) => at(start),
        };
        count += 1;
        let mut other = reader_behind(text, count);
        assert_eq!(other.read_raw().map(RawValue::as_str), Ok(expected.source().unwrap()));
        assert_eq!(other.span().end(), expected.span().unwrap().end());
        assert_eq!(other.read_raw().map(RawValue::as_str), Ok(expected.source().unwrap()));
        assert_eq!(other.path(), expected.location().unwrap().path_in(text));
        assert!(other.all(|token| token.is_ok()));
    }
    assert_eq!(reader.read_raw().map(RawValue::as_str), Ok(document.root().source().unwrap()));
}

#[test]
fn the_path_the_depth_and_the_place_are_those_of_the_last_token() {
    let text = "{\"a/b\":[1,\n{\"~\":[]}],\"\\u0063\":2}";
    let mut reader = Reader::new(text);
    let mut seen = vec![(reader.path(), reader.depth(), reader.span().range())];
    while let Some(token) = reader.next() {
        token.unwrap();
        seen.push((reader.path(), reader.depth(), reader.span().range()));
    }
    let expected = [
        ("", 0, 0..0),
        ("", 0, 0..1),
        ("/a~1b", 1, 1..6),
        ("/a~1b", 1, 7..8),
        ("/a~1b/0", 2, 8..9),
        ("/a~1b/1", 2, 11..12),
        ("/a~1b/1/~0", 3, 12..15),
        ("/a~1b/1/~0", 3, 16..17),
        ("/a~1b/1/~0", 3, 17..18),
        ("/a~1b/1", 2, 18..19),
        ("/a~1b", 1, 19..20),
        ("/c", 1, 21..29),
        ("/c", 1, 30..31),
        ("", 0, 31..32),
    ];
    assert_eq!(seen, expected.map(|(path, depth, span)| (String::from(path), depth, span)));
    assert_eq!((reader.location().line(), reader.location().column()), (2, 21));
}

#[test]
fn after_an_error_there_are_no_tokens_and_the_error_stays() {
    for text in TEXTS {
        let mut reader = Reader::new(text);
        let place = |reader: &Reader<'_>| (reader.span(), reader.depth(), reader.path(), reader.location());
        let mut last = place(&reader);
        let error = loop {
            match reader.next() {
                Some(Ok(_)) => last = place(&reader),
                other => break other,
            }
        };
        let Some(Err(error)) = error else {
            continue;
        };
        assert!(reader.next().is_none() && reader.next().is_none());
        assert_eq!(reader.read_raw().unwrap_err(), error);
        assert!(reader.next().is_none());
        assert_eq!(place(&reader), last, "{text}");
    }
}

/// A fault in what is passed over is found, and the limits count there too.
#[test]
fn what_is_passed_over_is_checked() {
    let kind = |options: &ParseOptions, text: &str| {
        let mut reader = options.reader(text);
        assert_eq!(reader.next(), Some(Ok(Token::StartArray)));
        assert!(reader.next().is_some_and(|token| token.is_ok()));
        reader.read_raw().map(|_| ()).map_err(|error| error.kind())
    };
    let none = ParseOptions::new();
    assert_eq!(kind(&none, r#"[[1,"\n"],x"#), Ok(()));
    assert_eq!(kind(&none, r#"[[1,"\x"]]"#), Err(ParseErrorKind::InvalidEscape));
    assert_eq!(kind(&none, "[[1,"), Err(ParseErrorKind::UnexpectedEnd));
    assert_eq!(kind(&none.clone().max_depth(2), "[[[]]]"), Err(ParseErrorKind::DepthLimit));
    assert_eq!(kind(&none.clone().max_values(3), "[[1,2]]"), Err(ParseErrorKind::ValueLimit));
    assert_eq!(
        kind(&none.reject_duplicate_keys(), r#"[{"a":1,"\u0061":2}]"#),
        Err(ParseErrorKind::DuplicateKey)
    );
}

/// The text behind the value is only looked at if the value is that of the whole text.
#[test]
fn a_raw_value_of_the_whole_text_has_nothing_behind_it() {
    for text in TEXTS {
        for options in all_options() {
            let mut reader = options.reader(text);
            let expected = options.parse_document(text);
            match (reader.read_raw(), &expected) {
                (Ok(raw), Ok(document)) => assert_eq!(Some(raw.as_str()), document.root().source()),
                (raw, _) => assert_eq!(raw.err().as_ref(), expected.as_ref().err(), "{text}"),
            }
            assert!(reader.next().is_none());
        }
    }
    let mut reader = Reader::new("[1] x");
    assert!(reader.next().is_some() && reader.read_raw().is_ok());
    assert_eq!(
        reader.next().map(|token| token.map_err(|error| error.kind())),
        Some(Err(ParseErrorKind::UnexpectedCharacter))
    );
}

#[test]
fn only_a_string_with_an_escape_is_copied() {
    let borrowed: Vec<_> = Reader::new(r#"{"a":"b","\u0063":"\u0064"}"#)
        .filter_map(|token| match token {
            Ok(Token::Key(text) | Token::String(text)) => Some((matches!(text, Cow::Borrowed(_)), text.into_owned())),
            _ => None,
        })
        .collect();
    let expected = [(true, "a"), (true, "b"), (false, "c"), (false, "d")];
    assert_eq!(borrowed, expected.map(|(borrowed, text)| (borrowed, String::from(text))));
}

#[test]
fn a_text_of_any_depth_is_read() {
    let levels = if cfg!(miri) { 500 } else { 200_000 };
    let text = "[".repeat(levels) + &"]".repeat(levels);
    assert_eq!(Reader::new(&text).flatten().count(), 2 * levels);
    assert_eq!(Reader::new(&text).read_raw().map(RawValue::as_str), Ok(text.as_str()));
}

/// The limit is 4 GiB for everybody else.
#[test]
fn a_text_past_the_longest_is_read_up_to_there() {
    let texts = [
        r#"{"a":[1,"bcd",null],"\u00e9":[]}"#.as_bytes(),
        "[\"\u{e9}\u{20ac}\u{1f600}\",12345,x]".as_bytes(),
        b"[1,\"a\xff\",2]",
        b"   7   ",
    ];
    for text in texts {
        for longest in 0..=u32::try_from(text.len()).unwrap() {
            let limits = Limits { longest, ..Limits::NONE };
            let expected = read::read_document(text, limits).map(drop);
            let mut reader = Reader::with_limits(ReaderText::from_bytes(text, limits), limits);
            let read = reader.by_ref().try_for_each(|token| token.map(drop));
            assert_eq!(read, expected, "{} of {longest}", text.escape_ascii());
            assert!(reader.next().is_none());
            if let Ok(text) = str::from_utf8(text) {
                let mut reader = Reader::with_limits(ReaderText::new(text, limits), limits);
                assert_eq!(reader.read_raw().map(drop), expected);
            }
        }
    }
}

#[test]
fn debug_shows_where_the_reader_is() {
    let mut reader = Reader::new(r#"[1,{"a":2}]"#);
    assert_eq!(format!("{reader:?}"), r#"Reader { span: 0..0, path: "", .. }"#);
    assert!(reader.by_ref().take(4).all(|token| token.is_ok()));
    assert_eq!(format!("{reader:?}"), r#"Reader { span: 4..7, path: "/1/a", .. }"#);
}
