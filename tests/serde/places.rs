//! The place of what does not fit a type.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use jstrict::{Array, Deserializer, Document, Error, ErrorKind, Location, NumberBuf, Value, from_slice, from_str, from_value};
use serde::{
    Deserialize,
    de::{self, DeserializeOwned, Unexpected},
};

/// A model with a struct in an array in a struct.
#[derive(Deserialize, Debug)]
struct Config {
    name: String,
    servers: Vec<Server>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Server {
    host: String,
    port: u16,
    #[serde(default)]
    mode: Mode,
    limits: Option<BTreeMap<u8, NumberBuf>>,
    #[serde(default)]
    pair: (u8, u8),
}

#[derive(Deserialize, Debug, Default)]
enum Mode {
    #[default]
    Plain,
    Tls {
        version: u8,
    },
    Limit(u8),
}

#[test]
fn the_model_reads_what_fits_it() {
    let members = [
        r#""host": "b""#,
        r#""port": 80"#,
        r#""mode": {"Tls": {"version": 3}}"#,
        r#""limits": {"1": 2.50}"#,
        r#""pair": [1, 2]"#,
    ];
    let config: Config = from_str(&config(&members)).unwrap();
    assert_eq!(config.name, "é");
    let [first, second] = <[Server; 2]>::try_from(config.servers).unwrap();
    assert!(matches!(
        (first.host.as_str(), first.port, first.mode, first.limits, first.pair),
        ("a", 1, Mode::Plain, None, (0, 0))
    ));
    let limits = second.limits.unwrap();
    assert_eq!((second.host.as_str(), second.port, limits[&1].as_str(), second.pair), ("b", 80, "2.50", (1, 2)));
    assert!(matches!(second.mode, Mode::Tls { version: 3 }));
    assert!(matches!(from_str(r#"{"Limit": 5}"#), Ok(Mode::Limit(5))));
}

/// The line, the column and the text of what `error` is about in `text`.
fn place<'a>(error: &Error, text: &'a str) -> (usize, usize, &'a str) {
    let at = error.location().unwrap();
    (at.line(), at.column(), text.get(at.span().range()).unwrap())
}

/// A config with `members` in the second of its servers, on lines of their own.
fn config(members: &[&str]) -> String {
    let first = r#"{"host": "a", "port": 1}"#;
    format!(
        "{{\n  \"name\": \"é\",\n  \"servers\": [{first}, {{\n    {}\n  }}]\n}}",
        members.join(",\n    ")
    )
}

/// The place at which a config with `members` in a server is wrong, and the message without it.
fn wrong<const N: usize>(members: [&str; N]) -> ((usize, usize, String), String) {
    let text = config(&members);
    let error = from_str::<Config>(&text).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Serde);
    let (line, column, what) = place(&error, &text);
    assert_eq!(error.to_string(), format!("{error:#} at line {line}, column {column}"));
    // However it is read, the error is the same, except that a value knows no places.
    let doc = Document::parse(&text).unwrap();
    assert_eq!(from_slice::<Config>(text.as_bytes()).unwrap_err(), error);
    assert_eq!(from_value::<Config>(&doc).unwrap_err(), error);
    assert_eq!(Config::deserialize(Deserializer::new(&doc)).unwrap_err(), error);
    let without = from_value::<Config>(&Value::from(&doc)).unwrap_err();
    assert_eq!((without.location(), without.to_string()), (None, format!("{error:#}")));
    ((line, column, what.into()), format!("{error:#}"))
}

#[test]
fn a_wrong_field_of_a_nested_struct_is_reported_with_its_line_and_its_column() {
    assert_eq!(wrong([r#""host": "b""#, r#""port": "http""#]).0, (5, 13, r#""http""#.into()));
    assert_eq!(wrong([r#""host": "b""#, r#""port": 65536"#]).0, (5, 13, "65536".into()));
    assert_eq!(wrong([r#""host": "b""#, r#""port": 1.5"#]).0, (5, 13, "1.5".into()));
    assert_eq!(wrong([r#""port": 1"#, r#""host": null"#]).0, (5, 13, "null".into()));
}

#[test]
fn a_missing_field_is_reported_at_the_object_that_misses_it() {
    let (place, message) = wrong([r#""host": "b""#]);
    assert_eq!(place, (3, 41, "{\n    \"host\": \"b\"\n  }".into()));
    assert!(message.contains("`port`"), "{message}");
}

#[test]
fn a_key_that_a_type_does_not_want_is_reported_at_the_key() {
    assert_eq!(wrong([r#""host": "b""#, r#""port": 1"#, r#""user": {}"#]).0, (6, 5, r#""user""#.into()));
    assert_eq!(wrong([r#""host": "b""#, r#""port": 1"#, r#""host": "c""#]).0, (6, 5, r#""host""#.into()));
    assert_eq!(
        wrong([r#""host": "b", "port": 1"#, r#""limits": {"1": 1, "x": 1}"#]).0,
        (5, 24, r#""x""#.into())
    );
}

#[test]
fn a_place_has_the_path_of_the_field_that_does_not_fit() {
    let path = |members: &[&str]| {
        let text = config(members);
        let error = from_str::<Config>(&text).unwrap_err();
        error.location().unwrap().path_in(&text)
    };
    let host = r#""host": "b""#;
    assert_eq!(path(&[host, r#""port": "http""#]), "/servers/1/port");
    assert_eq!(path(&[host]), "/servers/1");
    assert_eq!(path(&[host, r#""port": 1"#, r#""us\ter": {}"#]), "/servers/1/us\ter");
    assert_eq!(path(&[host, r#""port": 1"#, r#""limits": {"1": 1, "x/": 1}"#]), "/servers/1/limits/x~1");
    assert_eq!(
        path(&[host, r#""port": 1"#, r#""mode": {"Tls": {"version": -1}}"#]),
        "/servers/1/mode/Tls/version"
    );
    assert_eq!(path(&[host, r#""port": 1"#, r#""pair": [1, 2, 3, 4]"#]), "/servers/1/pair/2");
    assert_eq!(path(&[host, r#""port": ]"#]), "/servers/1/port");
}

#[test]
fn a_part_of_a_variant_is_reported_where_it_stands() {
    let mode = |mode: &str| wrong([r#""host": "b", "port": 1"#, &format!(r#""mode": {mode}"#)]).0;
    assert_eq!(mode(r#""None""#), (5, 13, r#""None""#.into()));
    assert_eq!(mode(r#"{"None": 1}"#), (5, 14, r#""None""#.into()));
    assert_eq!(mode(r#"{"Tls": {"version": -1}}"#), (5, 33, "-1".into()));
    assert_eq!(mode(r#"{"Tls": {}}"#), (5, 21, "{}".into()));
    assert_eq!(mode(r#"{"Limit": 256}"#), (5, 23, "256".into()));
    assert_eq!(mode(r#"{"Plain": 1}"#), (5, 23, "1".into()));
    assert_eq!(mode(r#""Limit""#), (5, 13, r#""Limit""#.into()));
    assert_eq!(mode("{}"), (5, 13, "{}".into()));
    assert_eq!(mode("7"), (5, 13, "7".into()));
}

#[test]
fn an_array_of_another_length_is_reported_at_the_first_item_too_many() {
    let pair = |pair: &str| wrong([r#""host": "b", "port": 1"#, &format!(r#""pair": {pair}"#)]).0;
    assert_eq!(pair("[1, 2, 3, 4]"), (5, 20, "3".into()));
    assert_eq!(pair("[1]"), (5, 13, "[1]".into()));
    // The message has the parts that are there and those that the type took.
    for text in ["[1, 2, 3, 4, 5]", "[1, 2, [], {}, null]"] {
        let error = from_str::<(u8, u8)>(text).unwrap_err();
        assert_eq!(error.to_string(), "invalid length 5, expected 2 at line 1, column 8");
    }
}

#[test]
fn a_type_of_the_crate_is_reported_like_any_other() {
    assert_eq!(wrong([r#""host": "b", "port": 1"#, r#""limits": {"1": "a"}"#]).0, (5, 21, r#""a""#.into()));
}

/// The place in `text` of the error that it gives for `T`.
fn place_of<T: DeserializeOwned>(text: &str) -> (usize, usize) {
    let error = from_str::<T>(text).err().unwrap();
    let (line, column, _) = place(&error, text);
    (line, column)
}

#[test]
fn an_error_after_a_value_was_read_is_reported_at_the_value() {
    #[derive(Deserialize)]
    #[serde(try_from = "String")]
    struct Even;

    impl TryFrom<String> for Even {
        type Error = &'static str;

        fn try_from(text: String) -> Result<Even, &'static str> {
            if text.len().is_multiple_of(2) { Ok(Even) } else { Err("odd") }
        }
    }

    assert_eq!(place_of::<Vec<Even>>("[\"ab\",\n \"abc\"]"), (2, 2));
    assert_eq!(place_of::<Even>("\n  \"abc\""), (2, 3));
}

/// serde reads a buffer without its source, so the error stands where the buffer was filled.
#[test]
fn an_error_from_a_buffer_is_reported_at_what_was_buffered() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Untagged {
        Number(u8),
    }

    assert_eq!(from_str::<Untagged>("1").unwrap(), Untagged::Number(1));
    assert_eq!(place_of::<BTreeMap<String, Untagged>>("{\"a\": 1,\n \"b\": [true]}"), (2, 7));
}

/// A list that leaves out what does not fit.
#[test]
fn errors_that_a_type_drops_take_time_in_proportion_to_the_text() {
    /// An item, or nothing if it is another one.
    struct Tolerant(Option<u32>);

    impl<'de> Deserialize<'de> for Tolerant {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Tolerant, D::Error> {
            Ok(Tolerant(u32::deserialize(deserializer).ok()))
        }
    }

    let text = format!("[{}7]", r#""abcdefg","#.repeat(100_000));
    let start = Instant::now();
    let items: Vec<Tolerant> = from_str(&text).unwrap();
    assert_eq!((items.len(), items.iter().filter_map(|item| item.0).sum()), (100_001, 7));
    // Counting the lines in front of each of them would take minutes.
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

/// A program can read the parts of a document one by one, and each part can be wrong.
#[test]
fn errors_about_many_parts_take_time_in_proportion_to_the_text() {
    let document = Document::parse(format!("[{}7]", "\"abcdefg\",\n".repeat(100_000))).unwrap();
    let start = Instant::now();
    for (item, line) in document.root().as_array().unwrap().iter().take(100_000).zip(1..) {
        let error = from_value::<u32>(item).unwrap_err();
        assert_eq!(error.location().map(Location::line), Some(line));
        // Counting the lines in front of each of them would take minutes, so this stops at the limit.
        assert!(start.elapsed() < Duration::from_secs(20), "{line} parts in {:?}", start.elapsed());
    }
}

/// A list of what is wrong with each row, which a program shows to a person.
#[test]
fn an_error_that_a_type_keeps_has_its_place() {
    /// What was read, or the text of the error.
    struct Checked(Result<u8, String>);

    impl<'de> Deserialize<'de> for Checked {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Checked, D::Error> {
            Ok(Checked(u8::deserialize(deserializer).map_err(|error| error.to_string())))
        }
    }

    let rows: Vec<Checked> = from_str("[\n  1,\n  300,\n  true\n]").unwrap();
    let errors: Vec<_> = rows.into_iter().filter_map(|row| row.0.err()).collect();
    assert_eq!(
        errors,
        ["expected u8, found 300 at line 3, column 3", "expected u8, found true at line 4, column 3"]
    );
}

/// A type that puts the message of another error into its own.
#[test]
fn an_error_has_its_place_once() {
    #[derive(Debug)]
    struct Price;

    impl<'de> Deserialize<'de> for Price {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Price, D::Error> {
            u8::deserialize(deserializer)
                .map(|_| Price)
                .map_err(|error| de::Error::custom(format!("bad price: {error}")))
        }
    }

    let alone = from_str::<Price>("\n300").unwrap_err();
    let in_a_list = from_str::<Vec<Price>>("[1,\n 300]").unwrap_err();
    for (error, place) in [(alone, "line 2, column 1"), (in_a_list, "line 2, column 2")] {
        assert_eq!(error.to_string(), format!("bad price: expected u8, found 300 at {place}"));
        assert_eq!(format!("{error:#}"), "bad price: expected u8, found 300");
    }
}

/// The text of a string can be a secret, and errors end in logs.
#[test]
fn no_message_shows_the_text_of_a_string() {
    fn message<T: DeserializeOwned>(text: &str) -> String {
        format!("{0} {0:#} {0:?}", from_str::<T>(text).err().unwrap())
    }

    let secret = r#""hunter2""#;
    let messages = [
        message::<u8>(secret),
        message::<f64>(secret),
        message::<bool>(secret),
        message::<char>(secret),
        message::<()>(secret),
        message::<Vec<u8>>(secret),
        message::<Server>(secret),
        message::<BTreeMap<u8, u8>>(r#"{"hunter2":1}"#),
        message::<NumberBuf>(secret),
        message::<Array>(secret),
        message::<Config>(&format!(r#"{{"name":"a","servers":[{secret}]}}"#)),
    ];
    for message in messages {
        assert!(
            message.contains("expected ") && message.contains("found a string") && !message.contains("hunter2"),
            "{message}"
        );
    }
    assert!(message::<u8>("300").contains("300") && message::<u8>("true").contains("true"));
    assert!(message::<Mode>(r#""Tsl""#).contains("Tsl"));
    let long = message::<u8>(&"9".repeat(100_000));
    assert!(long.len() < 1_000 && long.contains("100000 characters"), "{long}");
}

/// A type that computes a number can refuse one that JSON has no text for.
#[test]
fn a_message_can_name_a_float_that_is_no_number() {
    #[derive(Debug)]
    struct Root;

    impl<'de> Deserialize<'de> for Root {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Root, D::Error> {
            let root = f64::deserialize(deserializer)?.sqrt();
            Err(de::Error::invalid_value(Unexpected::Float(root), &"a real root"))
        }
    }

    let message = |text: &str| from_str::<Root>(text).unwrap_err().to_string();
    assert_eq!(message("6.25"), "expected a real root, found 2.5 at line 1, column 1");
    let of_nan = message("-1");
    assert!(
        of_nan.starts_with("expected a real root, found ") && of_nan.ends_with(" at line 1, column 1"),
        "{of_nan}"
    );
}

#[test]
fn a_text_that_is_not_json_keeps_the_error_of_the_parser() {
    let error = from_str::<Config>("{\n  \"name\": }").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Parse);
    assert_eq!(error.location().map(|at| (at.line(), at.column())), Some((2, 11)));
    assert!(from_slice::<Value>(b"\"\xff\"").unwrap_err().parse_error().is_some());
}

#[test]
fn a_path_from_another_crate_stands_beside_the_place() {
    let text = config(&[r#""host": "b""#, r#""port": "http""#]);
    let doc = Document::parse(&text).unwrap();
    let error = serde_path_to_error::deserialize::<_, Config>(Deserializer::new(&doc)).unwrap_err();
    assert_eq!(error.path().to_string(), "servers[1].port");
    assert_eq!(place(error.inner(), &text), (5, 13, r#""http""#));
}
