//! `from_str` and `from_slice` read a type straight from the text. A caller can't tell, because the type and the error
//! are always those that come from a document.
//!
//! The types here do what a reader of a text has to be careful with: they ignore values, stop early, go on after an
//! error or a panic, and ask for more after the end.

use std::{
    collections::BTreeMap,
    fmt::{self, Debug},
    panic::{AssertUnwindSafe, catch_unwind},
};

use jstrict::{Document, Error, NumberBuf, RawValue, Value, from_slice, from_value};
use jstrict_oracles::pairs::Random;
use proptest::{
    prelude::{any, prop_assert_eq, proptest},
    sample::Index,
};
use serde::{
    Deserialize,
    Deserializer,
    de::{DeserializeOwned, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess, Visitor},
};

use crate::properties::{cases, values};

/// The type that `text` holds, or its error, by way of a document.
fn by_a_document<T: DeserializeOwned>(text: &[u8]) -> Result<T, Error> {
    from_value(&Document::parse(text)?)
}

/// Reads `text` in both ways, which have to agree, and returns what they give.
fn both<T: DeserializeOwned + Debug + PartialEq>(text: &str) -> Result<T, Error> {
    let read = from_slice::<T>(text.as_bytes());
    assert_eq!(read, by_a_document(text.as_bytes()), "{text}");
    read
}

/// Implements `Deserialize` for `$name` with the methods of a visitor.
macro_rules! visited {
    ($name:ident, $ask:ident $(($($argument:expr),*))?, $($methods:tt)*) => {
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<$name, D::Error> {
                struct Own;

                impl<'de> Visitor<'de> for Own {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("something else")
                    }

                    $($methods)*
                }

                deserializer.$ask($($($argument,)*)? Own)
            }
        }
    };
}

/// Takes nothing from the deserializer.
#[derive(Debug, PartialEq)]
struct Untouched;

impl<'de> Deserialize<'de> for Untouched {
    fn deserialize<D: Deserializer<'de>>(_deserializer: D) -> Result<Untouched, D::Error> {
        Ok(Untouched)
    }
}

/// Keeps the numbers of an array and counts what is something else.
#[derive(Debug, PartialEq)]
struct Forgiving(Vec<u8>, usize);

visited! {
    Forgiving, deserialize_seq,
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Forgiving, A::Error> {
        let mut read = Forgiving(Vec::new(), 0);
        loop {
            match items.next_element() {
                Ok(Some(number)) => read.0.push(number),
                Ok(None) => return Ok(read),
                Err(_) => read.1 += 1,
            }
        }
    }
}

/// Is `None` for anything that it can't read.
#[derive(Debug, PartialEq)]
struct OrNothing<T>(Option<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OrNothing<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<OrNothing<T>, D::Error> {
        Ok(OrNothing(T::deserialize(deserializer).ok()))
    }
}

/// Panics on `true`.
#[derive(Debug, PartialEq)]
struct Panics(Vec<u8>);

impl<'de> Deserialize<'de> for Panics {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Panics, D::Error> {
        struct Own;

        impl<'de> Visitor<'de> for Own {
            type Value = Panics;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("no `true`")
            }

            fn visit_bool<E>(self, is_true: bool) -> Result<Panics, E> {
                assert!(!is_true, "a type that panics on `true`");
                Ok(Panics(Vec::new()))
            }

            fn visit_u64<E>(self, _number: u64) -> Result<Panics, E> {
                Ok(Panics(Vec::new()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Panics, A::Error> {
                let mut read = Vec::new();
                while let Some(Panics(more)) = items.next_element()? {
                    read.push(more.len().try_into().unwrap());
                }
                Ok(Panics(read))
            }
        }

        deserializer.deserialize_any(Own)
    }
}

/// Catches the panic of each of its items.
#[derive(Debug, PartialEq)]
struct Catches(Vec<Option<Panics>>);

visited! {
    Catches, deserialize_seq,
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Catches, A::Error> {
        let mut read = Vec::new();
        loop {
            match catch_unwind(AssertUnwindSafe(|| items.next_element())) {
                Ok(item) => match item? {
                    Some(item) => read.push(Some(item)),
                    None => return Ok(Catches(read)),
                },
                Err(_) => read.push(None),
            }
        }
    }
}

/// Reads the first item only.
#[derive(Debug, PartialEq)]
struct First(u8);

visited! {
    First, deserialize_seq,
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<First, A::Error> {
        Ok(First(items.next_element()?.unwrap_or_default()))
    }
}

/// Asks for more after the end.
#[derive(Debug, PartialEq)]
struct Insists(Vec<u8>);

visited! {
    Insists, deserialize_seq,
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Insists, A::Error> {
        let mut read = Vec::new();
        for _ in 0..5 {
            read.extend(items.next_element::<u8>()?);
        }
        Ok(Insists(read))
    }
}

/// Reads the keys of an object and none of its values.
#[derive(Debug, PartialEq)]
struct Keys(Vec<String>);

visited! {
    Keys, deserialize_map,
    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Keys, A::Error> {
        let mut keys = Vec::new();
        while let Some(key) = members.next_key()? {
            keys.push(key);
        }
        Ok(Keys(keys))
    }
}

/// Reads one key and nothing behind it.
#[derive(Debug, PartialEq)]
struct FirstKey(Option<String>);

visited! {
    FirstKey, deserialize_map,
    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<FirstKey, A::Error> {
        members.next_key().map(FirstKey)
    }
}

/// Asks for a value before any key, and again after it had one.
#[derive(Debug, PartialEq)]
struct Values;

visited! {
    Values, deserialize_map,
    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Values, A::Error> {
        if members.next_key::<IgnoredAny>()?.is_some() {
            members.next_value::<IgnoredAny>()?;
        }
        members.next_value::<IgnoredAny>()?;
        Ok(Values)
    }
}

/// Reads the name of a variant and not its content.
#[derive(Debug, PartialEq)]
struct Name(String);

visited! {
    Name, deserialize_enum("Name", &[]),
    fn visit_enum<A: EnumAccess<'de>>(self, variant: A) -> Result<Name, A::Error> {
        variant.variant().map(|(name, _content)| Name(name))
    }
}

/// Doesn't look at a variant at all.
#[derive(Debug, PartialEq)]
struct Nameless;

visited! {
    Nameless, deserialize_enum("Nameless", &[]),
    fn visit_enum<A: EnumAccess<'de>>(self, _variant: A) -> Result<Nameless, A::Error> {
        Ok(Nameless)
    }
}

/// Takes the content of a variant as an array, whatever the name is.
#[derive(Debug, PartialEq)]
struct Content(Insists);

visited! {
    Content, deserialize_enum("Content", &[]),
    fn visit_enum<A: EnumAccess<'de>>(self, variant: A) -> Result<Content, A::Error> {
        let (IgnoredAny, content) = variant.variant()?;
        content.newtype_variant().map(Content)
    }
}

/// Takes a string only if it can keep a reference to it, which a string with an escape in a document allows too.
#[derive(Debug, PartialEq)]
struct Borrows(String);

visited! {
    Borrows, deserialize_str,
    fn visit_borrowed_str<E>(self, text: &'de str) -> Result<Borrows, E> {
        Ok(Borrows(text.into()))
    }
}

#[derive(Deserialize, Debug, PartialEq)]
struct Everything {
    text: Option<String>,
    number: Option<NumberBuf>,
    float: Option<f64>,
    integer: Option<i64>,
    list: Option<Vec<Value>>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

#[derive(Deserialize, Debug, PartialEq)]
enum Shape {
    Empty,
    One(u8),
    Two(u8, String),
    Named { a: Value },
}

/// Every type that is worth a try on any text.
fn every_type(text: &str) {
    drop(both::<Value>(text));
    drop(both::<Vec<OrNothing<u8>>>(text));
    drop(both::<BTreeMap<String, OrNothing<Vec<u8>>>>(text));
    drop(both::<BTreeMap<i8, OrNothing<u8>>>(text));
    drop(both::<Vec<Vec<Untouched>>>(text));
    drop(both::<Vec<IgnoredAnyOf>>(text));
    drop(both::<Forgiving>(text));
    drop(both::<OrNothing<Forgiving>>(text));
    drop(both::<Vec<Forgiving>>(text));
    drop(both::<Vec<First>>(text));
    drop(both::<Insists>(text));
    drop(both::<Keys>(text));
    drop(both::<Vec<Keys>>(text));
    drop(both::<FirstKey>(text));
    drop(both::<OrNothing<Values>>(text));
    drop(both::<Name>(text));
    drop(both::<Vec<Name>>(text));
    drop(both::<Vec<Nameless>>(text));
    drop(both::<Content>(text));
    drop(both::<Vec<Borrows>>(text));
    drop(both::<Everything>(text));
    drop(both::<Vec<Shape>>(text));
    drop(both::<Vec<Option<f64>>>(text));
    drop(both::<Vec<(f32, f32)>>(text));
    drop(both::<(u8, OrNothing<String>)>(text));
    drop(both::<serde_json::Value>(text));
}

/// Ignores a value, and can be compared.
#[derive(Debug, PartialEq)]
struct IgnoredAnyOf;

impl<'de> Deserialize<'de> for IgnoredAnyOf {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<IgnoredAnyOf, D::Error> {
        IgnoredAny::deserialize(deserializer).map(|IgnoredAny| IgnoredAnyOf)
    }
}

#[test]
fn a_type_that_goes_on_after_an_error_reads_the_other_parts() {
    assert_eq!(both("[1, \"a\", [2, {}], 300, 3]"), Ok(Forgiving(vec![1, 3], 3)));
    assert_eq!(both("[[1, [2]], [\"]\", 3]]"), Ok(vec![Forgiving(vec![1], 1), Forgiving(vec![3], 1)]));
    let texts: BTreeMap<String, OrNothing<Vec<u8>>> = both(r#"{"a": [1, [2]], "b": [3]}"#).unwrap();
    assert_eq!(texts.into_values().collect::<Vec<_>>(), [OrNothing(None), OrNothing(Some(vec![3]))]);
    assert_eq!(
        both("[1, tru]").map_err(|error: Error| error.to_string()),
        Err::<Forgiving, _>(both::<Value>("[1, tru]").unwrap_err().to_string())
    );
}

#[test]
fn a_type_that_leaves_a_value_alone_ignores_it() {
    assert_eq!(both("[1, {\"a\": [\"]\"]}, null]"), Ok(vec![Untouched, Untouched, Untouched]));
    assert_eq!(both(" [[]] "), Ok(Untouched));
    assert_eq!(
        both(r#"{"a": [1, 2], "\u0062": {"c": 3}, "d": 4}"#),
        Ok(Keys(vec!["a".into(), "b".into(), "d".into()]))
    );
    assert_eq!(both(r#"{"a": [1, 2]}"#), Ok(FirstKey(Some("a".into()))));
    assert!(both::<FirstKey>(r#"{"a": 1, "b": 2}"#).is_err());
    assert!(both::<Untouched>("[1").is_err());
    assert!(both::<Untouched>("[1] 2").is_err());
}

#[test]
fn a_type_that_stops_early_is_an_error() {
    assert_eq!(both("[1]"), Ok(First(1)));
    assert_eq!(both("[]"), Ok(First(0)));
    assert!(both::<First>("[1, 2]").is_err());
    assert!(both::<Values>(r#"{"a": 1}"#).is_err());
    assert!(both::<Values>("{}").is_err());
}

#[test]
fn nothing_comes_after_the_end() {
    assert_eq!(both("[1, 2]"), Ok(Insists(vec![1, 2])));
    assert_eq!(both("[[1], [2]]"), Ok(vec![Insists(vec![1]), Insists(vec![2])]));
}

#[test]
fn a_variant_can_be_read_in_part() {
    assert_eq!(both(r#"{"a": [1]}"#), Ok(Name("a".into())));
    assert_eq!(
        both(r#"["a", {"\u0062": {}}, "\n"]"#),
        Ok(vec![Name("a".into()), Name("b".into()), Name("\n".into())])
    );
    assert_eq!(both(r#"["a", {"b": 1}]"#), Ok(vec![Nameless, Nameless]));
    assert_eq!(both(r#"{"a": [1]}"#), Ok(Content(Insists(vec![1]))));
    for text in [r#""a""#, "{}", r#"{"a": [1], "b": 2}"#, r#"{"a": 1}"#] {
        assert!(both::<Content>(text).is_err(), "{text}");
    }
    assert_eq!(
        both(r#"["\u0045mpty", {"Two": [1, "\u0062"]}]"#),
        Ok(vec![Shape::Empty, Shape::Two(1, "b".into())])
    );
}

#[test]
fn a_string_with_an_escape_can_be_borrowed_as_from_a_document() {
    assert_eq!(both(r#"["a", "\u0062"]"#), Ok(vec![Borrows("a".into()), Borrows("b".into())]));
}

/// After a panic the reader of a text may stand in the middle of a value.
#[test]
fn a_type_that_catches_a_panic_reads_the_other_parts() {
    assert_eq!(both("[1, true, 2]"), Ok(Catches(vec![Some(Panics(vec![])), None, Some(Panics(vec![]))])));
    assert_eq!(both("[[1, true, 5], [2]]"), Ok(Catches(vec![None, Some(Panics(vec![0]))])));
    assert_eq!(both("[[[[true, 1], 1], 1]]"), Ok(Catches(vec![None])));
}

#[test]
fn a_fault_anywhere_comes_before_a_wrong_type() {
    for text in [
        "{\"a\": 1, \"b\": x}",
        "[\"a\", 1, ]",
        "[\"a\"] 1",
        "[\"a\", 1",
        "[\"\\x\"]",
        "[\"a\", \"\u{1}\"]",
    ] {
        assert!(both::<Vec<u8>>(text).unwrap_err().parse_error().is_some(), "{text}");
        every_type(text);
    }
    let not_utf_8 = b"[\"a\", 1, \"\xff\"]";
    assert_eq!(from_slice::<Vec<u8>>(not_utf_8), by_a_document(not_utf_8));
}

#[test]
fn a_raw_value_keeps_its_text_without_the_whitespace_around_it() {
    let raw = |text: &str| from_slice::<Vec<Box<RawValue>>>(text.as_bytes()).map(|raw| raw.iter().map(|raw| raw.as_str().to_owned()).collect::<Vec<_>>());
    assert_eq!(
        raw(" [ 1.50 , { \"a\" : [ ] }\n, \"\\u0061\" ] ").unwrap(),
        ["1.50", "{ \"a\" : [ ] }", "\"\\u0061\""]
    );
    let text = " \t{ \"b\": 1 }\r\n ";
    assert_eq!(from_slice::<Box<RawValue>>(text.as_bytes()).unwrap().as_str(), "{ \"b\": 1 }");
}

/// How many texts the test of whitespace reads.
const SPACED: u64 = if cfg!(debug_assertions) { 3_000 } else { 100_000 };

/// How a text is indented. The reader guesses each line from the ones before, and every text has lines that don't fit.
struct Layout {
    /// What a line starts with for each level.
    step: &'static str,
    /// What is in front of it.
    line_end: &'static str,
    /// One in how many places has whitespace of another kind.
    regular: usize,
}

impl Layout {
    /// Chooses one.
    fn any(random: &mut Random) -> Layout {
        let mut choose = |choices: &[&'static str]| choices[random.below(choices.len())];
        Layout {
            step: choose(&["", " ", "  ", "   ", "    ", "        ", "\t", "\t\t", "\t "]),
            line_end: choose(&["\n", "\n", "\n", "\r\n", " \n", "\n\n", ""]),
            regular: [2, 5, 20, 1_000][random.below(4)],
        }
    }

    /// Adds a line break and the indentation of `depth` levels to `text`, or other whitespace.
    fn new_line(&self, text: &mut String, depth: usize, random: &mut Random) {
        if random.below(self.regular) > 0 {
            text.push_str(self.line_end);
            text.push_str(&self.step.repeat(depth));
            return;
        }
        for _ in 0..random.below(4) {
            let part = ["\n", "\r\n", "\r", "\t", " ", "        ", "\n\n\n", "\n    ", self.step][random.below(9)];
            text.push_str(&part.repeat(random.below(5)));
        }
    }
}

/// Adds a value to `text` whose parts are at `depth`. The deeper it's, the fewer containers it has.
fn add_value(text: &mut String, depth: usize, layout: &Layout, random: &mut Random) {
    let kind = if depth > 40 { 0 } else { random.below(4 + depth / 3) };
    let (open, close, is_object) = match kind {
        1 => ('[', ']', false),
        2 => ('{', '}', true),
        _ => {
            let leaves = ["0", "7", "300", "-1.5e2", "true", "null", "\"\"", "\"a, ]\"", "\"b\\n\"", "12345678901"];
            text.push_str(leaves[random.below(leaves.len())]);
            return;
        }
    };
    text.push(open);
    let count = random.below(5);
    for part in 0..count {
        if part > 0 {
            text.push(',');
        }
        layout.new_line(text, depth, random);
        if is_object {
            text.push_str(["\"a\"", "\"b\"", "\"One\"", "\"12\""][random.below(4)]);
            text.push_str([":", ": ", " : ", ":\n"][random.below(4)]);
        }
        add_value(text, depth + 1, layout, random);
        text.push_str(["", "", "", " "][random.below(4)]);
    }
    if count > 0 || random.below(3) == 0 {
        layout.new_line(text, depth - 1, random);
    }
    text.push(close);
}

/// The lines of a text are where the ones before let expect them, or anywhere else, and a fault can be in between.
#[test]
fn whitespace_of_any_kind_is_passed_as_in_a_document() {
    for seed in 0..SPACED {
        let random = &mut Random::new(seed);
        let layout = Layout::any(random);
        let mut text = String::new();
        layout.new_line(&mut text, 0, random);
        add_value(&mut text, 1, &layout, random);
        layout.new_line(&mut text, 0, random);
        every_type(&text);
        let at = random.below(text.len());
        match random.below(5) {
            0 => text.truncate(at),
            1 => text.insert_str(at, ["\u{b}", "\u{a0}", "\0", "x", ",", "]", "}", "\""][random.below(8)]),
            2 => drop(text.remove(at)),
            3 => text.insert_str(at, "\n  "),
            _ => text.push_str(["]", ",", "\n1", "\u{c}"][random.below(4)]),
        }
        every_type(&text);
    }
}

proptest! {
    #![proptest_config(cases())]

    /// A text with any fault in any place, and also without one.
    #[test]
    fn every_type_is_the_same_as_from_a_document(value in values(), at in any::<Index>(), change in 0..6, byte in "[\\[\\]{},:\"0-9a\\\\ .e-]") {
        let mut text = value.to_string();
        every_type(&text);
        let at = at.index(text.len());
        if text.is_char_boundary(at) {
            match change {
                0 => text.truncate(at),
                1 => text.insert_str(at, &byte),
                2 => drop(text.remove(at)),
                3 => text.insert(at, ' '),
                4 => text.push_str(&byte),
                _ => text.insert_str(at, "\n    "),
            }
            every_type(&text);
        }
        prop_assert_eq!(text.len(), text.len());
    }
}
