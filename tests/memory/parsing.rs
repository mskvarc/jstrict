//! How much memory a document takes, and what the parser says when there is not enough of it.

use std::mem::size_of;

use jstrict::{Document, ParseError, ParseErrorKind, ParseOptions, Value, ValueRef};

use crate::allocator::{Then, held, holding_at_most, most_held, spare_blocks_like_the_last, with_blocks_of, with_only};

/// What the parser says of `text` if no block may have more than `largest` bytes.
fn parse_with_blocks_of(largest: usize, text: &str) -> Result<(), (ParseErrorKind, usize)> {
    with_blocks_of(largest, || Document::parse(text)).map(drop).map_err(|error| fault(&error))
}

/// What `parse` says if it may hold `most` bytes at once.
fn parse_with_at_most(most: usize, parse: impl FnOnce() -> Result<(), ParseError>) -> Result<(), (ParseErrorKind, usize)> {
    holding_at_most(most, parse).map_err(|error| fault(&error))
}

/// The kind of an error and the offset of its first byte.
fn fault(error: &ParseError) -> (ParseErrorKind, usize) {
    (error.kind(), error.location().span().start())
}

/// Eight nodes of 16 bytes are reserved for the shortest text, and 64 bytes stand behind each.
const FOR_ANY_TEXT: usize = 8 * 16 + 64;

#[test]
fn a_document_holds_less_than_20_bytes_for_each_byte_of_its_text() {
    let texts = |count: usize| {
        [
            " ".repeat(count) + "0",
            "[".repeat(count) + &"]".repeat(count),
            r#"{"":"#.repeat(count) + "0" + &"}".repeat(count),
            format!("[{}0]", "0,".repeat(count)),
            format!("[{}[]]", "[],".repeat(count)),
            format!("{{{}\"\":0}}", r#""":0,"#.repeat(count)),
            format!("{{{}\"\":0}}", r#""\n":0,"#.repeat(count)),
            format!("[{}0]", r#""\n","#.repeat(count)),
            format!("\"{}\"", r"\n".repeat(count)),
            format!("\"{}\"", "a".repeat(count)),
            "1".repeat(count),
        ]
    };
    for text in [1, 10, 1_000, 100_000].into_iter().flat_map(texts) {
        let before = held();
        let document = Document::parse(&text);
        let bytes = held() - before;
        assert!(document.is_ok_and(|document| document.source() == text));
        assert!(bytes < 20 * text.len() + FOR_ANY_TEXT, "{bytes} bytes for {} of {:.20}", text.len(), text);
    }
}

#[test]
fn a_text_whose_values_find_no_memory_is_too_large() {
    let too_large = |offset| Err((ParseErrorKind::InputTooLarge, offset));
    // A node has 16 bytes, so there can be no more than 106. That's too few for what the list expects of the text, and it
    // grows by an eighth and eight each time, to 8, 17, 27, 38, 50, 64, 80 and 98 nodes, and 118 are too many. The first
    // node is that of the array, so there is none for the 98th number, at 1 + 2 * 97.
    let numbers = format!("[{}0]", "0,".repeat(800));
    assert_eq!(parse_with_blocks_of(1_700, &numbers), too_large(195));
    assert_eq!(parse_with_blocks_of(16 * 1_700, &numbers), Ok(()));
    // There is no memory for the text.
    assert_eq!(parse_with_blocks_of(1_600, &numbers), too_large(0));
}

/// The copy of the text takes 9,068 bytes. The start of the string takes 6,032 with a little room behind it, and what does not
/// fit there has to move it, to 12,064 or at least 6,831. The nodes take 64 bytes, because there is no memory for more.
#[test]
fn a_text_whose_decoded_string_finds_no_memory_is_too_large() {
    let text = format!("\"{}\\n{}\"", "a".repeat(6_000), "a".repeat(3_000));
    let parse = || Document::parse(&text).map(drop);
    assert_eq!(parse_with_at_most(15_600, parse), Err((ParseErrorKind::InputTooLarge, 6_019)));
    assert_eq!(parse_with_at_most(27_300, parse), Ok(()));
}

/// The lists of a value are many times as long as the text of its numbers.
#[test]
fn a_value_whose_lists_find_no_memory_is_too_large() {
    let numbers = format!("[{}0]", "0,".repeat(100_000));
    let members = format!("{{{}\"\":0}}", r#""":0,"#.repeat(100_000));
    for text in [numbers, members] {
        let answer = with_blocks_of(1_000_000, || Value::parse(&text));
        assert_eq!(answer.map(drop).map_err(|error| error.kind()), Err(ParseErrorKind::InputTooLarge));
    }
}

/// The items take more than the text, and move whenever the memory that they are in is full.
#[test]
fn an_array_that_finds_no_memory_at_its_end_is_too_large() {
    let text = format!("[{}null]", "null,".repeat(100_000));
    let parse = || Value::parse(&text).map(drop);
    let with_room_for = |items: usize| parse_with_at_most(text.len() + items * size_of::<Value>(), parse);
    for items in [0, 50_000, 100_000] {
        assert_eq!(with_room_for(items).map_err(|(kind, _)| kind), Err(ParseErrorKind::InputTooLarge));
    }
    assert_eq!(with_room_for(350_000), Ok(()));
}

/// A text of a size for which most lists have to grow, and with keys enough for an index.
fn texts() -> Vec<(&'static str, String)> {
    let members = |key: fn(usize) -> String, count: usize| -> String {
        let members: Vec<_> = (0..count).map(|number| format!("{:?}:{number}", key(number))).collect();
        format!("{{{}}}", members.join(","))
    };
    let long = "a".repeat(20_000);
    vec![
        ("numbers", format!("[{}0]", "0,".repeat(3_000))),
        ("strings", format!("[{}0]", r#""a","\n","#.repeat(1_000))),
        ("a long string", format!("[{long:?}]")),
        ("a long number", "7".repeat(20_000)),
        ("a long decoded string", format!(r#"["{long}\n{long}"]"#)),
        ("different keys", members(|number| format!("key {number}"), 2_000)),
        ("equal keys", members(|_| String::from("a"), 2_000)),
        ("large objects", format!("[{}0]", (members(|number| number.to_string(), 150) + ",").repeat(15))),
        ("small objects", format!("[{}0]", r#"{"a":[],"b":{"c":1}},"#.repeat(300))),
        ("levels", "[".repeat(3_000) + &"]".repeat(3_000)),
        ("a long key twice", format!("{{{long:?}:1,{long:?}:2}}")),
        (
            "deep items in an array that waits",
            format!("[[{}0]{}]", "[[0]],".repeat(1_000), ",0".repeat(3_000)),
        ),
        (
            "deep members in an object that waits",
            format!(r#"[{{{}"b":0}},"#, r#""a":{"a":[0]},"#.repeat(1_000)),
        ),
        ("a fault at the end", format!("[{}}}", "[0],".repeat(1_000))),
        ("an end that comes too early", r#"{"a":["#.repeat(1_000)),
    ]
}

/// A function that parses a text, which it takes with its buffer.
type Way = fn(&ParseOptions, String) -> Result<(), ParseError>;

/// Whatever is left of the memory, the parser gives the right answer or says that there is not enough. It never ends the
/// program, which would end this test. Only the one block of the error itself is spared.
#[test]
fn a_parse_has_an_answer_at_every_limit() {
    const STEPS: usize = 60;
    assert!(Document::parse("").is_err());
    spare_blocks_like_the_last();
    let options = [
        ParseOptions::new(),
        ParseOptions::new().max_depth(2_999),
        ParseOptions::new().reject_duplicate_keys(),
        ParseOptions::new().reject_duplicate_keys().max_depth(3_000),
    ];
    // Each takes a buffer that was there before, because the copy of it is not the work of the parser.
    let ways: [Way; 3] = [
        |options, text| options.parse_document(text).map(drop),
        |options, text| options.parse_document_owned(text).map(drop),
        |options, text| options.parse_value(text).map(drop),
    ];
    for (name, text) in texts() {
        for options in &options {
            for way in ways {
                let buffer = text.clone();
                let (expected, needed) = most_held(|| way(options, buffer));
                let mut refused = 0;
                for step in 0..=STEPS {
                    let buffer = text.clone();
                    let answer = parse_with_at_most(needed * step / STEPS, || way(options, buffer));
                    let is_too_large = answer.as_ref().is_err_and(|(kind, _)| *kind == ParseErrorKind::InputTooLarge);
                    refused += usize::from(is_too_large);
                    assert!(
                        is_too_large || answer == expected.as_ref().map_err(fault).copied(),
                        "{name} at step {step}: {answer:?}"
                    );
                }
                assert!((1..=STEPS).contains(&refused), "{name}: {refused}");
            }
        }
    }
}

/// The sampled limits above can miss a step, and a value in a block has several owners in the middle of one. So here every
/// single block is refused once, alone and with all the later ones. What was there is given back, once and completely.
#[test]
fn a_parse_gives_everything_back_whichever_block_it_does_not_get() {
    assert!(Document::parse("").is_err());
    spare_blocks_like_the_last();
    let ways: [Way; 4] = [
        |options, text| options.parse_value(text).map(drop),
        |options, text| options.clone().reject_duplicate_keys().parse_value(text).map(drop),
        |options, text| options.clone().max_depth(4_000).max_values(100_000).parse_value(text).map(drop),
        |options, text| options.parse_document(text).map(drop),
    ];
    let long = "a".repeat(100);
    let part = format!(r#"{{"{long}":"{long}","a":["{long}",[1,"\n{long}",{{}}],"{long}"],"b":[[],{{"{long}":[7]}}]}}"#);
    let flat = |count: usize| format!("[{}{part}]", (part.clone() + ",").repeat(count));
    let nested = |depth: usize| [r#"[1,{"a":"#.repeat(depth), part.clone(), r#","b":[]}]"#.repeat(depth)].concat();
    let large = |count: usize| {
        let members: Vec<_> = (0..count).map(|number| format!(r#""{number}{long}":{part}"#)).collect();
        format!("{{{}}}", members.join(","))
    };
    let own = [flat(0), flat(3), flat(60), nested(2), nested(100), large(20), large(60), format!("\"{long}\"")];
    for (number, text) in own.into_iter().chain(texts().into_iter().map(|(_, text)| text)).enumerate() {
        for (way, then) in (0..ways.len()).flat_map(|way| [(way, Then::Recovers), (way, Then::StaysOut)]) {
            let expected = ways[way](&ParseOptions::new(), text.clone()).map_err(|error| error.kind());
            let mut unneeded = 0;
            for blocks in 0.. {
                let buffer = text.clone();
                let before = held() - buffer.capacity();
                let (answer, asked) = with_only(blocks, then, || ways[way](&ParseOptions::new(), buffer));
                let kind = answer.map_err(|error| error.kind());
                assert_eq!(held(), before, "text {number}, {blocks} blocks, {then:?}: {kind:?}");
                if !asked {
                    break;
                }
                // If only one block is refused, a list can ask for a smaller one, and then the answer is the usual one. A
                // document also stays as it is without memory for a smaller copy of its table. A duplicate key in front of
                // another fault isn't looked for without memory, and then the other one is the answer.
                let is_other_fault = expected == Err(ParseErrorKind::DuplicateKey) && kind.is_err();
                // A value gives back what is left behind a long list, and keeps it if that's refused. That happens once at most.
                // A value outside of a block asks for the place of an index at the end, and does without it.
                unneeded += usize::from(matches!(then, Then::StaysOut) && kind == expected);
                let is_optional = matches!(then, Then::Recovers) || way == 1 && kind.is_err() || unneeded == 1 || way == 3 || cfg!(jstrict_unshared);
                assert!(
                    kind == Err(ParseErrorKind::InputTooLarge) || is_optional && (kind == expected || is_other_fault),
                    "text {number}, way {way}, {blocks} blocks, {then:?}: {kind:?}"
                );
            }
        }
    }
}

/// The index of a large object is only there to save time, so without memory for it a lookup scans.
#[test]
fn a_lookup_finds_every_key_without_memory_for_an_index() {
    let keys: Vec<_> = (0..200).map(|number| number.to_string()).collect();
    let members: Vec<_> = keys.iter().map(|key| format!("{key:?}:{key}")).collect();
    let text = format!("{{{}}}", members.join(","));
    for blocks in 0..8 {
        for then in [Then::StaysOut, Then::Recovers] {
            let value = Value::parse(&text).unwrap();
            let before = held();
            let object = value.as_object().unwrap();
            let find = || keys.iter().all(|key| object.get_last(key).is_some_and(|value| value.to_string() == *key));
            let (found, _) = with_only(blocks, then, || keys.iter().all(|key| object.contains_key(key)) && !object.contains_key("a"));
            assert!(found && find(), "{blocks} blocks, {then:?}");
            drop(value);
            assert!(held() < before);
        }
    }
}

/// A parse that finds no memory drops what it has, so a drop may not ask for any.
#[test]
fn a_drop_needs_no_memory() {
    for value in texts().iter().filter_map(|(_, text)| Value::parse(text).ok()) {
        with_blocks_of(0, || drop(value));
    }
}

/// The option is there for texts from somebody else, so what a deep one costs does not grow with it, but for the copy.
#[test]
fn a_text_that_is_too_deep_takes_no_more_memory_than_its_copy() {
    const LEVELS: usize = 4_000_000;
    let options = [ParseOptions::new().max_depth(64), ParseOptions::new().max_depth(64).reject_duplicate_keys()];
    let text = "[".repeat(LEVELS);
    let object = r#"{"":"#.repeat(LEVELS / 4);
    for options in options {
        for (text, offset) in [(&text, 64), (&object, 4 * 64)] {
            let too_deep = Err((ParseErrorKind::DepthLimit, offset));
            let most = text.len() + 20_000;
            assert_eq!(parse_with_at_most(most, || options.parse_document(text).map(drop)), too_deep);
            assert_eq!(parse_with_at_most(most, || options.parse_value(text).map(drop)), too_deep);
            let buffer = text.clone();
            assert_eq!(parse_with_at_most(most, || options.parse_document_owned(buffer).map(drop)), too_deep);
        }
    }
}

/// The same for one with too many values, besides the memory of those that it may have.
#[test]
fn a_text_with_too_many_values_takes_no_more_memory_than_its_copy() {
    const VALUES: usize = 1_000;
    let options = [
        ParseOptions::new().max_values(VALUES),
        ParseOptions::new().max_values(VALUES).reject_duplicate_keys(),
    ];
    let text = "[".to_owned() + &"0,".repeat(8 << 20);
    for options in options {
        // The array is the first value, so the one too many is the number behind 999 others.
        let too_many = Some((ParseErrorKind::ValueLimit, 1 + 2 * (VALUES - 1)));
        let answers = [
            most_held(|| options.parse_document(&text).err()),
            most_held(|| options.parse_value(&text).err()),
        ];
        for (error, held) in answers {
            assert_eq!(error.as_ref().map(fault), too_many);
            assert!(held < text.len() + 200_000, "{held}");
        }
    }
}

/// The nodes of the text take more memory than its copy. Without all of them another value could be taken for the one at the
/// place.
#[test]
fn a_path_for_which_there_is_no_memory_is_empty() {
    let text = format!("[[{}0],[7]]", "0,".repeat(10_000));
    let document = Document::parse(&text).unwrap();
    let at = document.walk().last().and_then(ValueRef::location).unwrap();
    assert_eq!(at.path_in(&text), "/1/0");
    for most in [0, text.len() + 100, 2 * text.len()] {
        assert_eq!(holding_at_most(most, || at.path_in(&text)), "");
    }
}

/// The room for the nodes is a guess, and a text of one value does without most of it.
#[test]
fn a_text_with_few_values_needs_no_more_than_its_own_length() {
    let string = format!("\"{}\"", "a".repeat(100_000));
    assert_eq!(parse_with_blocks_of(string.len() + 100, &string), Ok(()));
}

#[test]
fn a_fault_of_the_grammar_comes_before_the_end_of_the_memory() {
    let text = format!("[0,x{}]", ",0".repeat(1_000));
    assert_eq!(parse_with_blocks_of(2_100, &text), Err((ParseErrorKind::UnexpectedCharacter, 3)));
}

/// The lists of a reader are those of the open containers and of their keys, and a string with an escape is copied twice. The
/// block of the error is there in every case.
#[test]
fn a_reader_that_finds_no_memory_says_that_the_text_is_too_large() {
    let options = ParseOptions::new().reject_duplicate_keys();
    let deep = "[".repeat(100_000) + &"]".repeat(100_000);
    let objects = r#"{"a":"#.repeat(50_000) + "0" + &"}".repeat(50_000);
    let keys: Vec<_> = (0..50_000).map(|number| format!("\"{number}\":0")).collect();
    let keys = format!("{{{}}}", keys.join(","));
    let long = "a".repeat(100_000);
    let decoded = [format!(r#"["\n{long}"]"#), format!(r#"{{"\n{long}":0}}"#)];
    for text in [&deep, &objects, &keys, &decoded[0], &decoded[1]] {
        assert!(options.reader(text).all(|token| token.is_ok()), "{text:.20}");
        for largest in [300, 1_000, 10_000, 90_000] {
            let mut reader = options.reader(text);
            let answer = with_blocks_of(largest, || reader.try_for_each(|token| token.map(drop)));
            assert_eq!(
                answer.map_err(|error| error.kind()),
                Err(ParseErrorKind::InputTooLarge),
                "{largest} bytes for {text:.20}"
            );
        }
    }
    // The buffer that the string is decoded in doubles until it has 166 KB, so there is memory for it and none for the copy.
    let mut reader = options.reader(&decoded[0]);
    let read = || reader.try_for_each(|token| token.map(drop));
    assert_eq!(parse_with_at_most(260_000, read), Err((ParseErrorKind::InputTooLarge, 1)));
    // The copy of the text itself.
    let mut reader = holding_at_most(100_000, || options.reader(&deep));
    assert_eq!(reader.next().unwrap().map_err(|error| fault(&error)), Err((ParseErrorKind::InputTooLarge, 0)));
    assert!(reader.next().is_none());
}
