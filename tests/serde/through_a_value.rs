//! Each function that writes a type against the value that `to_value` builds from it.
//!
//! [`Part`] calls every method of a serializer, also in ways that no derived type does: a map without some of its keys or
//! values, structs with private names, and containers that go on after an error of a part. Whatever it does, the text has to
//! be that of the value, or the error the same.

use std::fmt;
#[cfg(feature = "std")]
use std::io;

use jstrict::{Document, Error, ErrorKind, NumberBuf, Value, append_to_vec, to_string, to_value, to_vec};
use proptest::{
    collection::vec,
    prelude::{Just, Strategy, any, prop_assert_eq, prop_oneof, proptest},
    sample::select,
};
use serde::{
    Serialize,
    Serializer,
    ser::{Error as _, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple, SerializeTupleStruct, SerializeTupleVariant},
};
use serde_json::value::RawValue;

use crate::{
    on_the_stack_of_a_thread,
    properties::{cases, numbers, values},
};

/// Any call of a serializer.
#[derive(Debug)]
enum Part {
    /// One value without a part of its own.
    Scalar(Scalar),
    /// JSON that somebody has as a value or as a text already.
    Json(Json),
    /// `serialize_some`, or `serialize_newtype_struct` if there is a name.
    Wrapped(Option<&'static str>, Box<Part>),
    /// `serialize_newtype_variant`.
    NewtypeVariant(&'static str, Box<Part>),
    /// What has several parts.
    Parts(Container, Vec<Part>, OnError),
    /// `serialize_struct`, or `serialize_struct_variant` if the second name is there.
    Fields([Option<&'static str>; 2], Vec<(&'static str, Part)>, OnError),
    /// `serialize_map` with these calls.
    Map(Vec<Entry>, OnError),
}

/// The methods that take a value of Rust.
#[derive(Clone, Debug)]
enum Scalar {
    Bool(bool),
    Signed((i8, i16, i32, i64, i128)),
    Unsigned((u8, u16, u32, u64, u128)),
    Double(f64),
    Single(f32),
    Char(char),
    Text(String),
    Bytes(Vec<u8>),
    None,
    Unit,
    UnitStruct(&'static str),
    UnitVariant(&'static str),
    /// A type with `Display`, which writes these pieces.
    Displayed(Vec<String>),
    /// A type that cannot be written.
    Broken,
}

/// The types of the crate, and those of other crates that keep a text.
#[derive(Debug)]
enum Json {
    Value(Value),
    Document(Document),
    Number(NumberBuf),
    OtherRaw(Box<RawValue>),
    OtherNumber(serde_json::Number),
    #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
    Sonic(sonic_rs::OwnedLazyValue),
}

/// The methods that start an array.
#[derive(Clone, Copy, Debug)]
enum Container {
    Seq,
    Tuple,
    TupleStruct(&'static str),
    TupleVariant(&'static str),
}

/// A call of the serializer of a map.
#[derive(Debug)]
enum Entry {
    Key(Part),
    Value(Part),
}

/// What a container does when a part of it is an error.
#[derive(Clone, Copy, Debug)]
enum OnError {
    Stop,
    GoOn,
}

impl OnError {
    /// What becomes of `result`.
    fn of<E>(self, result: Result<(), E>) -> Result<(), E> {
        match self {
            OnError::Stop => result,
            OnError::GoOn => Ok(()),
        }
    }
}

/// Pieces of text that are written one by one.
struct Pieces<'a>(&'a [String]);

impl fmt::Display for Pieces<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|piece| f.write_str(piece))
    }
}

impl Serialize for Scalar {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Scalar::Bool(bool) => serializer.serialize_bool(*bool),
            Scalar::Signed(integers) => integers.serialize(serializer),
            Scalar::Unsigned(integers) => integers.serialize(serializer),
            Scalar::Double(float) => serializer.serialize_f64(*float),
            Scalar::Single(float) => serializer.serialize_f32(*float),
            Scalar::Char(char) => serializer.serialize_char(*char),
            Scalar::Text(text) => serializer.serialize_str(text),
            Scalar::Bytes(bytes) => serializer.serialize_bytes(bytes),
            Scalar::None => serializer.serialize_none(),
            Scalar::Unit => serializer.serialize_unit(),
            Scalar::UnitStruct(name) => serializer.serialize_unit_struct(name),
            Scalar::UnitVariant(name) => serializer.serialize_unit_variant("Enum", 0, name),
            Scalar::Displayed(pieces) => serializer.collect_str(&Pieces(pieces)),
            Scalar::Broken => Err(S::Error::custom("no text for this")),
        }
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Value(value) => value.serialize(serializer),
            Json::Document(document) => document.serialize(serializer),
            Json::Number(number) => number.serialize(serializer),
            Json::OtherRaw(raw) => raw.serialize(serializer),
            Json::OtherNumber(number) => number.serialize(serializer),
            #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
            Json::Sonic(raw) => raw.serialize(serializer),
        }
    }
}

/// Writes `parts` with the methods of one of serde's traits for a container.
macro_rules! write_parts {
    ($container:expr, $method:ident, $parts:expr, $on_error:expr) => {{
        let mut container = $container?;
        for part in $parts {
            $on_error.of(container.$method(part))?;
        }
        container.end()
    }};
}

/// Writes `fields` with the methods of one of serde's traits for a struct.
macro_rules! write_fields {
    ($container:expr, $fields:expr, $on_error:expr) => {{
        let mut container = $container?;
        for (key, value) in $fields {
            $on_error.of(container.serialize_field(key, value))?;
        }
        container.end()
    }};
}

impl Container {
    /// Writes `parts` in a container of this kind.
    fn write<S: Serializer>(self, parts: &[Part], on_error: OnError, serializer: S) -> Result<S::Ok, S::Error> {
        let len = parts.len();
        match self {
            Container::Seq => write_parts!(serializer.serialize_seq(None), serialize_element, parts, on_error),
            Container::Tuple => write_parts!(serializer.serialize_tuple(len), serialize_element, parts, on_error),
            Container::TupleStruct(name) => write_parts!(serializer.serialize_tuple_struct(name, len), serialize_field, parts, on_error),
            Container::TupleVariant(name) => {
                write_parts!(serializer.serialize_tuple_variant("Enum", 0, name, len), serialize_field, parts, on_error)
            }
        }
    }
}

/// Writes the struct `name` with these fields, or the variant if there is one.
fn write_struct<S: Serializer>(
    [name, variant]: [Option<&'static str>; 2],
    fields: &[(&'static str, Part)],
    on_error: OnError,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let (name, len) = (name.unwrap_or("Struct"), fields.len());
    match variant {
        None => write_fields!(serializer.serialize_struct(name, len), fields, on_error),
        Some(variant) => write_fields!(serializer.serialize_struct_variant(name, 0, variant, len), fields, on_error),
    }
}

/// Writes a map with these calls.
fn write_map<S: Serializer>(entries: &[Entry], on_error: OnError, serializer: S) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(None)?;
    for entry in entries {
        let result = match entry {
            Entry::Key(key) => map.serialize_key(key),
            Entry::Value(value) => map.serialize_value(value),
        };
        on_error.of(result)?;
    }
    map.end()
}

/// Each container has a function of its own, because a debug build keeps room on the stack for all that a function has.
impl Serialize for Part {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Part::Scalar(scalar) => scalar.serialize(serializer),
            Part::Json(json) => json.serialize(serializer),
            Part::Wrapped(None, part) => serializer.serialize_some(part),
            Part::Wrapped(Some(name), part) => serializer.serialize_newtype_struct(name, part),
            Part::NewtypeVariant(name, part) => serializer.serialize_newtype_variant("Enum", 0, name, part),
            Part::Parts(container, parts, on_error) => container.write(parts, *on_error, serializer),
            Part::Fields(names, fields, on_error) => write_struct(*names, fields, *on_error, serializer),
            Part::Map(entries, on_error) => write_map(entries, *on_error, serializer),
        }
    }
}

/// What every function gives that writes `part` as text.
fn straight(part: &(impl Serialize + ?Sized)) -> Result<String, Error> {
    let text = to_string(part);
    assert_eq!(to_vec(part).as_deref(), text.as_deref().map(str::as_bytes));
    let mut behind = b"before".to_vec();
    let appended = append_to_vec(&mut behind, part);
    assert_eq!(appended, text.as_ref().map(|_| ()).map_err(Clone::clone));
    assert_eq!(behind, [b"before", text.as_deref().unwrap_or("").as_bytes()].concat());
    #[cfg(feature = "std")]
    assert_eq!(streamed(part), text);
    text
}

/// What an `io::Write` gets of `part`.
#[cfg(feature = "std")]
fn streamed(part: &(impl Serialize + ?Sized)) -> Result<String, Error> {
    let mut out = Vec::new();
    match jstrict::to_writer(&mut out, part) {
        Ok(()) => Ok(String::from_utf8(out).unwrap()),
        Err(error) => {
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            Err(error.downcast().unwrap())
        }
    }
}

/// What a value gives for `part`.
fn through_a_value(part: &(impl Serialize + ?Sized)) -> Result<String, Error> {
    to_value(part).map(|value| value.to_string())
}

/// Checks that the text of `part` is that of its value, or the error the same.
fn assert_same(part: &(impl Serialize + ?Sized)) {
    assert_eq!(straight(part), through_a_value(part));
}

/// Names of structs: usual ones, those of jstrict, `serde_json` and sonic-rs for a text, and marks that jstrict does not know.
fn names() -> impl Strategy<Value = &'static str> {
    select(vec![
        "Name",
        "",
        "jstrict::Value",
        "$serde_json::private::Number",
        "$serde_json::private::RawValue",
        "$sonic_rs::private::JsonNumber",
        "$sonic_rs::LazyValue",
        "$other",
    ])
}

/// Names of fields and variants, some of which need an escape or are too long for the shortest way.
fn keys() -> impl Strategy<Value = &'static str> {
    select(vec![
        "a",
        "b",
        "",
        "quoted \"name\"",
        "sixteen bytes in",
        "a name with more than sixteen bytes",
        "caf\u{e9}\n",
    ])
}

/// Strings of up to 70 bytes, where some characters need an escape.
fn texts() -> impl Strategy<Value = String> {
    prop_oneof![any::<String>(), "[a-z ]{0,70}", "[a-z\u{e9}\"\\\\\n\t\u{0}-\u{1f}/\u{7f}]{0,60}"]
}

/// Values without a part of their own.
fn scalars() -> impl Strategy<Value = Scalar> {
    prop_oneof![
        any::<bool>().prop_map(Scalar::Bool),
        any::<(i8, i16, i32, i64, i128)>().prop_map(Scalar::Signed),
        any::<(u8, u16, u32, u64, u128)>().prop_map(Scalar::Unsigned),
        prop_oneof![any::<f64>(), any::<u64>().prop_map(f64::from_bits), Just(-0.0), Just(1e16)].prop_map(Scalar::Double),
        prop_oneof![any::<f32>(), any::<u32>().prop_map(f32::from_bits), Just(1e13)].prop_map(Scalar::Single),
        any::<char>().prop_map(Scalar::Char),
        texts().prop_map(Scalar::Text),
        vec(any::<u8>(), 0..5).prop_map(Scalar::Bytes),
        Just(Scalar::None),
        Just(Scalar::Unit),
        names().prop_map(Scalar::UnitStruct),
        keys().prop_map(Scalar::UnitVariant),
        vec(texts(), 0..4).prop_map(Scalar::Displayed),
        Just(Scalar::Broken),
    ]
}

/// JSON with and without whitespace, in each type that has some.
fn json() -> impl Strategy<Value = Json> {
    let texts = (values(), any::<bool>()).prop_map(|(value, indented)| if indented { format!("{value:#}") } else { value.to_string() });
    let texts = texts.boxed();
    let others = prop_oneof![
        texts.clone().prop_map(|text| Json::OtherRaw(RawValue::from_string(text).unwrap())),
        numbers().prop_map(|number| Json::OtherNumber(serde_json::from_str(number.as_str()).unwrap())),
    ];
    #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
    let others = prop_oneof![others, texts.clone().prop_map(|text| Json::Sonic(sonic_rs::from_str(&text).unwrap()))];
    prop_oneof![
        values().prop_map(Json::Value),
        texts.prop_map(|text| Json::Document(Document::parse(text).unwrap())),
        numbers().prop_map(Json::Number),
        others,
    ]
}

/// What a container does after an error.
fn on_error() -> impl Strategy<Value = OnError> {
    prop_oneof![Just(OnError::Stop), Just(OnError::GoOn)]
}

/// Any part, up to six levels deep.
fn parts() -> impl Strategy<Value = Part> {
    let single = prop_oneof![4 => scalars().prop_map(Part::Scalar), 1 => json().prop_map(Part::Json)];
    single.prop_recursive(6, 40, 6, |part| {
        let containers = prop_oneof![
            Just(Container::Seq),
            Just(Container::Tuple),
            names().prop_map(Container::TupleStruct),
            keys().prop_map(Container::TupleVariant),
        ];
        let variants = prop_oneof![Just(None), keys().prop_map(Some)];
        // Mostly in turn, and with a key or a value too many here and there.
        let entries = prop_oneof![
            4 => (part.clone(), part.clone()).prop_map(|(key, value)| vec![Entry::Key(key), Entry::Value(value)]),
            4 => (texts(), part.clone()).prop_map(|(key, value)| vec![Entry::Key(Part::Scalar(Scalar::Text(key))), Entry::Value(value)]),
            1 => part.clone().prop_map(|key| vec![Entry::Key(key)]),
            1 => part.clone().prop_map(|value| vec![Entry::Value(value)]),
        ];
        prop_oneof![
            (prop_oneof![Just(None), names().prop_map(Some)], part.clone()).prop_map(|(name, part)| Part::Wrapped(name, Box::new(part))),
            (keys(), part.clone()).prop_map(|(name, part)| Part::NewtypeVariant(name, Box::new(part))),
            (containers, vec(part.clone(), 0..6), on_error()).prop_map(|(container, parts, on_error)| Part::Parts(container, parts, on_error)),
            (names().prop_map(Some), variants, vec((keys(), part), 0..6), on_error()).prop_map(|(name, variant, fields, on_error)| Part::Fields(
                [name, variant],
                fields,
                on_error
            )),
            (vec(entries, 0..6), on_error()).prop_map(|(entries, on_error)| Part::Map(entries.into_iter().flatten().collect(), on_error)),
        ]
    })
}

proptest! {
    #![proptest_config(cases())]

    #[test]
    fn a_type_has_the_text_of_its_value_or_the_same_error(part in parts()) {
        prop_assert_eq!(straight(&part), through_a_value(&part));
    }
}

/// The text of `part`, after a comparison with that of its value.
pub(crate) fn text(part: &(impl Serialize + ?Sized)) -> String {
    assert_same(part);
    to_string(part).unwrap()
}

/// The message of the error for `part`, after a comparison with the error of its value.
pub(crate) fn refused(part: &(impl Serialize + ?Sized)) -> String {
    assert_same(part);
    to_string(part).unwrap_err().to_string()
}

/// A map with this key, whose value is an empty array.
fn with_key(key: Part) -> Part {
    Part::Map(vec![Entry::Key(key), Entry::Value(Part::Scalar(Scalar::Bytes(vec![])))], OnError::Stop)
}

#[test]
fn a_string_of_any_length_with_any_escape_at_any_place_is_the_same() {
    for length in 0..=70 {
        let plain = "a".repeat(length);
        assert_eq!(text(&plain), format!("\"{plain}\""));
        for escaped in (0..0x20).chain([b'"', b'\\', 0x7f]) {
            for at in 0..length {
                let mut text = plain.clone().into_bytes();
                text[at] = escaped;
                let text = String::from_utf8(text).unwrap();
                assert_same(&text);
                assert_same(&with_key(Part::Scalar(Scalar::Text(text.clone()))));
                assert_same(&Part::Scalar(Scalar::Displayed(vec![text, plain.clone()])));
            }
        }
    }
}

/// A copy of 16 bytes can end inside of a character.
#[test]
fn a_character_of_several_bytes_at_any_place_is_the_same() {
    for character in ["\u{e9}", "\u{20ac}", "\u{1f600}"] {
        for before in 0..=70 {
            for around in ["", "\n", "\"b", "\u{e9}"] {
                let string = format!("{}{around}{character}{around}", "a".repeat(before));
                let pieces = vec!["a".repeat(before), character.to_owned(), string.clone()];
                assert!(text(&string).contains(character));
                assert_same(&with_key(Part::Scalar(Scalar::Text(string))));
                assert_same(&Part::Scalar(Scalar::Displayed(pieces)));
            }
        }
    }
}

#[test]
fn a_key_that_is_no_string_gets_quotation_marks_or_is_an_error() {
    let float = |float| with_key(Part::Scalar(Scalar::Double(float)));
    assert_eq!([text(&float(0.5)), text(&float(-1e300))], [r#"{"0.5":[]}"#, r#"{"-1e+300":[]}"#]);
    assert_eq!(text(&with_key(Part::Scalar(Scalar::Bool(false)))), r#"{"false":[]}"#);
    assert_eq!(text(&with_key(Part::Json(Json::Number("1.50".parse().unwrap())))), r#"{"1.50":[]}"#);
    let raw = RawValue::from_string(r#""\u0041""#.into()).unwrap();
    assert_eq!(text(&with_key(Part::Json(Json::OtherRaw(raw)))), r#"{"A":[]}"#);
    assert_eq!(text(&with_key(Part::Wrapped(None, Box::new(Part::Scalar(Scalar::Char('a')))))), r#"{"a":[]}"#);
    assert_eq!(to_string(&float(f64::NAN)).unwrap_err().kind(), ErrorKind::NonFinite);
    assert_same(&float(f64::NAN));
    assert!(refused(&with_key(Part::Scalar(Scalar::None))).ends_with("this one is null"));
    assert!(refused(&with_key(with_key(Part::Scalar(Scalar::Text("a".into()))))).ends_with("this one is an object"));
    assert!(refused(&with_key(Part::Scalar(Scalar::Bytes(vec![1])))).ends_with("this one is an array"));
}

/// serde panics where such a type is asked for its text.
#[test]
fn a_type_that_fails_to_display_itself_is_an_error() {
    struct NoDisplay;

    impl fmt::Display for NoDisplay {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a part of it")?;
            Err(fmt::Error)
        }
    }

    impl Serialize for NoDisplay {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }

    assert!(refused(&NoDisplay).contains("display itself"));
    assert!(refused(&[(1, NoDisplay)]).contains("display itself"));
}

#[test]
fn a_container_that_goes_on_after_an_error_has_the_other_parts() {
    let scalar = |text: &str| Part::Scalar(Scalar::Text(text.into()));
    let broken = || Part::Scalar(Scalar::Broken);
    // An error behind the first part of something, whose text has begun by then.
    let half = || Part::Parts(Container::Seq, vec![scalar("a"), broken()], OnError::Stop);
    let array = Part::Parts(Container::Tuple, vec![half(), scalar("b"), half(), scalar("c"), half()], OnError::GoOn);
    assert_eq!(text(&array), r#"["b","c"]"#);
    let fields = Part::Fields([None, Some("V")], vec![("a", half()), ("b", scalar("b")), ("c", broken())], OnError::GoOn);
    assert_eq!(text(&fields), r#"{"V":{"b":"b"}}"#);
    let entries = vec![
        Entry::Value(scalar("without a key")),
        Entry::Key(half()),
        Entry::Key(scalar("a")),
        Entry::Value(half()),
        Entry::Key(scalar("b")),
        Entry::Key(scalar("c")),
        Entry::Value(scalar("d")),
    ];
    assert_eq!(text(&Part::Map(entries, OnError::GoOn)), r#"{"b":"d"}"#);
}

#[test]
fn the_limits_of_levels_and_of_wrappers_are_the_same() {
    /// `part` in as many of these as `count` says.
    fn nested(count: usize, part: Part, around: impl Fn(Part) -> Part) -> Part {
        (0..count).fold(part, |part, _| around(part))
    }

    on_the_stack_of_a_thread(|| {
        let array = |part| Part::Parts(Container::Seq, vec![part], OnError::Stop);
        let option = |part| Part::Wrapped(None, Box::new(part));
        let newtype = |part| Part::Wrapped(Some("Newtype"), Box::new(part));
        let null = || Part::Scalar(Scalar::Unit);
        let innermost: [fn() -> Part; 7] = [
            || Part::Scalar(Scalar::Unit),
            || Part::Scalar(Scalar::Bytes(vec![1])),
            || Part::Json(Json::Value(Value::parse("[[1]]").unwrap())),
            || Part::Json(Json::Number("1.50".parse().unwrap())),
            || Part::Json(Json::OtherRaw(RawValue::from_string("[1]".into()).unwrap())),
            || Part::NewtypeVariant("V", Box::new(Part::Scalar(Scalar::Unit))),
            || Part::Fields([None, Some("V")], vec![], OnError::Stop),
        ];
        for levels in 125..=129 {
            for part in innermost {
                assert_same(&nested(levels, part(), array));
            }
        }
        assert!(to_string(&nested(128, null(), array)).is_ok());
        assert!(refused(&nested(129, null(), array)).contains("128 levels"));
        for wrappers in 510..=513 {
            for part in innermost {
                assert_same(&nested(wrappers, part(), option));
                assert_same(&nested(wrappers, part(), newtype));
                // Counted over all levels, so each level has four here.
                assert_same(&nested(wrappers / 4, nested(wrappers % 4, part(), option), |part| {
                    array(nested(4, part, newtype))
                }));
            }
        }
        // A key counts the wrappers around the map and its own.
        for (around, own) in [(0, 512), (0, 513), (500, 11), (500, 12), (500, 13)] {
            let key = nested(own, Part::Scalar(Scalar::Char('a')), option);
            let part = nested(around, with_key(key), newtype);
            assert_eq!(straight(&part).is_ok(), around + own <= 512, "{around} and {own}");
            assert_same(&part);
        }
        assert!(to_string(&nested(512, null(), option)).is_ok());
        assert!(refused(&nested(513, null(), option)).contains("more than 512 options"));
    });
}
