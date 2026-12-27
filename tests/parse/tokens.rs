//! A text token by token against the reference, which reads it with a grammar of its own, on random texts, on texts with a fault
//! and on hostile ones.

use std::{
    env,
    iter,
    time::{Duration, Instant},
};

use jstrict::{Document, ParseError, ParseOptions, RawValue, Reader, Token};
use jstrict_oracles::{
    event::{Event, Number, repeats_a_key},
    layout::{Layout, write},
    pairs::{Random, pair},
    reference::read,
};

/// How many random texts are read.
fn cases() -> u32 {
    env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(2_000)
}

/// The tokens of a text as events, up to its end or its first fault.
fn events_of(reader: Reader<'_>) -> (Vec<Event>, Option<ParseError>) {
    let mut events = Vec::new();
    for token in reader {
        events.push(match token {
            Ok(Token::Null) => Event::Null,
            Ok(Token::Bool(bool)) => Event::Bool(bool),
            Ok(Token::Number(number)) => Event::Number(Number::Text(number.as_str().to_owned())),
            Ok(Token::String(text)) => Event::String(text.into_owned()),
            Ok(Token::Key(key)) => Event::Key(key.into_owned()),
            Ok(Token::StartArray) => Event::StartArray,
            Ok(Token::EndArray) => Event::EndArray,
            Ok(Token::StartObject) => Event::StartObject,
            Ok(Token::EndObject) => Event::EndObject,
            Ok(other) => panic!("a token without an event: {other:?}"),
            Err(error) => return (events, Some(error)),
        });
    }
    (events, None)
}

/// Calls `check` with random texts, compact and with whitespace.
fn for_random_texts(seed: u64, mut check: impl FnMut(&mut Random, &str)) {
    let mut random = Random::new(seed);
    for _ in 0..cases() {
        let (compact, _) = pair(&mut |bound| random.below(bound));
        let indented = write(&read(compact.as_bytes()).unwrap().events, Layout::Indented).unwrap();
        check(&mut random, &compact);
        check(&mut random, &indented);
    }
}

#[test]
fn the_tokens_of_a_text_are_those_of_the_reference() {
    for_random_texts(11, |_, text| {
        let expected = read(text.as_bytes()).unwrap().events;
        assert_eq!(events_of(Reader::new(text)), (expected.clone(), None), "{text}");
        let unique = ParseOptions::new().reject_duplicate_keys();
        assert_eq!(events_of(unique.reader(text)).1.is_some(), repeats_a_key(&expected), "{text}");
    });
}

#[test]
fn a_text_with_a_fault_gives_the_error_of_a_parse_behind_the_tokens_in_front_of_it() {
    for_random_texts(12, |random, text| {
        let whole = read(text.as_bytes()).unwrap().events;
        let mut broken = text.as_bytes().to_vec();
        let place = random.below(broken.len());
        match random.below(3) {
            0 => broken.truncate(place),
            1 => broken[place] = b"\x00\x1f \"\\,:[]{}0-.eun\x80\xff"[random.below(19)],
            _ => drop(broken.remove(place)),
        }
        let (events, error) = events_of(Reader::from_bytes(&broken));
        assert_eq!(error, Document::parse(&broken).err(), "{broken:?}");
        // The tokens that end in front of the change are read as before.
        let mut reader = Reader::new(text);
        let intact = iter::from_fn(|| reader.next().map(|_| reader.span().end()))
            .take_while(|&end| end < place)
            .count();
        assert_eq!(events.get(..intact), whole.get(..intact), "{broken:?}");
        if error.is_none() {
            assert_eq!(events, read(&broken).unwrap().events);
        }
    });
}

#[test]
fn a_raw_value_at_any_token_is_the_source_of_the_value_in_a_document() {
    for_random_texts(13, |random, text| {
        let document = Document::parse(text).unwrap();
        let mut sources = document.walk().map(|value| value.source().unwrap());
        let mut reader = Reader::new(text);
        while let Some(token) = reader.next() {
            if matches!(token.unwrap(), Token::Key(_) | Token::EndArray | Token::EndObject) {
                continue;
            }
            let source = sources.next().unwrap();
            if random.below(4) == 0 {
                let raw = reader.read_raw().unwrap();
                assert_eq!(raw.as_str(), source);
                let passed = Document::parse(raw).unwrap().walk().count();
                sources.by_ref().take(passed - 1).for_each(drop);
            }
        }
        assert_eq!(sources.next(), None);
    });
}

/// Every one of these would take minutes if a token or a key cost more than itself.
#[test]
fn hostile_texts_are_read_in_time_for_their_length() {
    const MANY: usize = 100_000;
    let start = Instant::now();
    let unique = ParseOptions::new().reject_duplicate_keys();
    let object = |key: &dyn Fn(usize) -> String| format!("{{{}}}", (0..MANY).map(key).collect::<Vec<_>>().join(","));
    let shapes = [
        ("[".repeat(MANY) + &"]".repeat(MANY), 2 * MANY),
        (r#"{"a":"#.repeat(MANY) + "1" + &"}".repeat(MANY), 3 * MANY + 1),
        (object(&|number| format!("\"{number}\":0")), 2 * MANY + 2),
        // The length, the first, the middle and the last byte are the same in all of them.
        (object(&|number| format!("\"a{number:06}a{:06}a\":0", MANY - number)), 2 * MANY + 2),
        (r#"{"a":1,"b":["#.repeat(MANY) + &"]}".repeat(MANY), 7 * MANY),
        (format!("\"{}\"", "\\u0001".repeat(MANY)), 1),
        (format!("[{}1]", "1.50 , ".repeat(MANY)), MANY + 3),
    ];
    for (text, count) in shapes {
        for options in [&ParseOptions::new(), &unique] {
            assert_eq!(options.reader(&text).map(Result::unwrap).count(), count);
            assert_eq!(options.reader(&text).read_raw().map(RawValue::as_str), Ok(&*text));
        }
        let raw = RawValue::parse(&text).unwrap();
        assert!(raw.is_equivalent(RawValue::parse(&format!("{text} ")).unwrap()));
    }
    assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
}
