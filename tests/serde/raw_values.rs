//! `RawValue` through serde: from documents, values and other formats, and as text again.

use std::{borrow::Cow, collections::BTreeMap, fmt, marker::PhantomData};

use jstrict::{Deserializer, Document, Error, ErrorKind, RawValue, Serializer, Value, from_str, from_value, to_string, to_value, to_vec};
use serde::{
    Deserialize,
    Deserializer as SerdeDeserializer,
    Serialize,
    Serializer as SerdeSerializer,
    de::{DeserializeSeed, Error as _, MapAccess, Visitor},
    forward_to_deserialize_any,
};
use serde_path_to_error::Track;

use crate::{LONG, nested, on_the_stack_of_a_thread, parse, recognition::Wrapper};

/// JSON with everything that only its text has.
const SPELLED: &str = r#"{"b" : 1.50, "a":[ "\u0041", -0,1E2 ],"b":null}"#;

/// The same as `Display` writes it.
const WRITTEN: &str = r#"{"b":1.50,"a":["A",-0,1E2],"b":null}"#;

#[derive(Serialize, Deserialize)]
struct Borrowing<'a> {
    #[serde(borrow)]
    held: &'a RawValue,
    maybe: Option<&'a RawValue>,
}

#[derive(Serialize, Deserialize, Debug)]
struct Owning {
    held: Box<RawValue>,
}

/// The text of an object that holds `json`.
fn holder(json: &str) -> String {
    format!(r#"{{"held":{json}}}"#)
}

#[test]
fn a_reference_borrows_from_the_source_of_a_document() {
    let doc = Document::parse(holder(SPELLED)).unwrap();
    let read: Borrowing<'_> = from_value(&doc).unwrap();
    let source = doc.root().get_required("held").unwrap().source().unwrap();
    assert_eq!((read.held.as_str(), read.held.as_str().as_ptr()), (source, source.as_ptr()));
    assert!(read.maybe.is_none());
    let whole: &RawValue = from_value(&doc).unwrap();
    assert_eq!(whole.as_str(), holder(SPELLED));
    let scalars = Document::parse(r#"["12", 12 , null,true]"#).unwrap();
    let scalars: Vec<&RawValue> = from_value(&scalars).unwrap();
    assert_eq!(scalars.into_iter().map(RawValue::as_str).collect::<Vec<_>>(), [r#""12""#, "12", "null", "true"]);
}

#[test]
fn a_reference_to_what_no_document_has_is_an_error() {
    let value = parse(&holder("[1]"));
    let error = from_value::<Borrowing<'_>>(&value).err().unwrap();
    assert_eq!(error.kind(), ErrorKind::Serde);
    assert!(error.to_string().contains("Box<RawValue>"), "{error}");
    let error = serde_json::from_str::<Borrowing<'_>>(&holder("[1]")).err().unwrap();
    assert!(error.to_string().contains("Box<RawValue>"), "{error}");
}

#[test]
fn a_text_stays_as_written_from_a_text_to_a_text() {
    let text = holder(SPELLED);
    let owning: Owning = from_str(&text).unwrap();
    assert_eq!(owning.held.as_str(), SPELLED);
    assert_eq!(
        (to_string(&owning).unwrap(), to_vec(&owning).unwrap()),
        (text.clone(), text.clone().into_bytes())
    );
    let doc = Document::parse(&text).unwrap();
    assert_eq!(
        to_string(&from_value::<Borrowing<'_>>(&doc).unwrap()).unwrap(),
        format!("{{\"held\":{SPELLED},\"maybe\":null}}")
    );
    assert_eq!(to_string(&*owning.held).unwrap(), SPELLED);
    let cow: Cow<'_, RawValue> = Cow::Borrowed(&owning.held);
    assert_eq!(to_string(&cow).unwrap(), SPELLED);
    assert_eq!(to_string(&from_str::<Cow<'_, RawValue>>(SPELLED).unwrap()).unwrap(), SPELLED);
}

#[test]
fn a_value_and_what_it_becomes_have_compact_text() {
    let owning: Owning = from_str(&holder(SPELLED)).unwrap();
    assert_eq!(to_value(&owning).unwrap().to_string(), holder(WRITTEN));
    let read: Owning = from_value(&parse(&holder(SPELLED))).unwrap();
    assert_eq!(read.held.as_str(), WRITTEN);
    for (json, expected) in [
        (r#""a\u0062\n""#, r#""ab\n""#),
        ("\"12\"", "\"12\""),
        ("1.50", "1.50"),
        ("null", "null"),
        ("true", "true"),
    ] {
        assert_eq!(from_value::<Box<RawValue>>(&parse(json)).unwrap().as_str(), expected);
    }
}

#[test]
fn any_depth_goes_through_without_the_stack() {
    on_the_stack_of_a_thread(|| {
        let text = holder(&nested(100_000).to_string());
        let owning: Owning = from_str(&text).unwrap();
        assert_eq!(to_string(&owning).unwrap(), text);
        let value = to_value(&owning).unwrap();
        assert_eq!(value.to_string(), text);
        assert_eq!(to_string(&from_value::<Owning>(&value).unwrap()).unwrap(), text);
    });
}

#[test]
fn another_format_gets_the_value_and_gives_one() {
    let owning: Owning = from_str(&holder(r#"{"b" : [1.50, "\u0041"], "a": 18446744073709551615}"#)).unwrap();
    let plain = r#"{"held":{"b":[1.5,"A"],"a":18446744073709551615}}"#;
    assert_eq!(serde_json::to_string(&owning).unwrap(), plain);
    let bytes = rmp_serde::to_vec_named(&owning).unwrap();
    assert_eq!(bytes, rmp_serde::to_vec_named(&parse(plain)).unwrap());
    assert_eq!(holder(rmp_serde::from_slice::<Owning>(&bytes).unwrap().held.as_str()), plain);
    let yaml: Owning = serde_yaml_ng::from_str("held:\n  b: [1, x]\n").unwrap();
    assert_eq!(yaml.held.as_str(), r#"{"b":[1,"x"]}"#);
    let json: Owning = serde_json::from_str(r#"{"held": [ 1, null ]}"#).unwrap();
    assert_eq!(json.held.as_str(), "[1,null]");
    // Another text format may have rounded it, which is an error for a value too.
    for wrong in [
        serde_json::from_str::<Owning>(r#"{"held": 1.50}"#).map_err(|error| error.to_string()),
        serde_yaml_ng::from_str("held: 1.5").map_err(|error| error.to_string()),
    ] {
        assert!(wrong.unwrap_err().contains("may be rounded"));
    }
    assert!(
        serde_json::to_string(&*Box::<RawValue>::try_from(LONG.to_owned()).unwrap())
            .unwrap_err()
            .to_string()
            .contains(LONG)
    );
}

#[test]
fn a_buffer_of_serde_gives_the_value() {
    #[derive(Serialize, Deserialize)]
    struct Flat {
        #[serde(flatten)]
        rest: BTreeMap<String, Box<RawValue>>,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Untagged {
        Holder(Owning),
    }

    #[derive(Serialize)]
    #[serde(tag = "t")]
    enum Tagged {
        Holder(Owning),
    }

    let text = holder(r#"[ 1.50, "\u0041" ]"#);
    let flat: Flat = from_str(&text).unwrap();
    assert_eq!(flat.rest["held"].as_str(), r#"[1.5,"A"]"#);
    let Untagged::Holder(untagged) = from_str(&text).unwrap();
    assert_eq!(untagged.held.as_str(), r#"[1.5,"A"]"#);
    // Written straight, without a buffer in between.
    assert_eq!(
        to_string(&Tagged::Holder(from_str(&text).unwrap())).unwrap(),
        r#"{"t":"Holder","held":[ 1.50, "\u0041" ]}"#
    );
    let flat = Flat {
        rest: BTreeMap::from([("held".to_owned(), from_str("[ 1.50 ]").unwrap())]),
    };
    assert_eq!(to_string(&flat).unwrap(), r#"{"held":[ 1.50 ]}"#);
}

#[test]
fn a_raw_value_is_a_key_if_the_value_is_one() {
    /// A map with this one key.
    struct Entry<'a>(&'a RawValue);

    impl Serialize for Entry<'_> {
        fn serialize<S: SerdeSerializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_map([(self.0, 1)])
        }
    }

    let map = |key: &str| {
        let entries = Entry(RawValue::parse(key).unwrap());
        assert_eq!(to_string(&entries), to_value(&entries).map(|value| value.to_string()));
        to_string(&entries).map_err(|error| error.kind())
    };
    assert_eq!(map(r#""\u0061""#).as_deref(), Ok(r#"{"a":1}"#));
    assert_eq!(map("1.50").as_deref(), Ok(r#"{"1.50":1}"#));
    assert_eq!(map("[1]"), Err(ErrorKind::Serde));
    assert_eq!(map("null"), Err(ErrorKind::Serde));
}

/// A key is a string, whatever was written as one, so it comes back with its quotation marks.
#[test]
fn a_raw_value_reads_a_key_as_json_text() {
    /// The one member of an object.
    #[derive(Debug)]
    struct Entry<K>(K, u8);

    impl<'de, K: Deserialize<'de>> Deserialize<'de> for Entry<K> {
        fn deserialize<D: SerdeDeserializer<'de>>(deserializer: D) -> Result<Entry<K>, D::Error> {
            struct Members<K>(PhantomData<K>);

            impl<'de, K: Deserialize<'de>> Visitor<'de> for Members<K> {
                type Value = Entry<K>;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("an object with a member")
                }

                fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Entry<K>, A::Error> {
                    let entry = members.next_entry()?.map(|(key, value)| Entry(key, value));
                    entry.ok_or_else(|| A::Error::custom("there is no member"))
                }
            }

            deserializer.deserialize_map(Members(PhantomData))
        }
    }

    for (text, key) in [
        (r#"{"a": 1}"#, r#""a""#),
        (r#"{"1.50": 1}"#, r#""1.50""#),
        (r#"{"\u0041\n\"": 1}"#, r#""A\n\"""#),
        (r#"{"": 1}"#, r#""""#),
    ] {
        for entry in [from_str(text), from_value(&parse(text))] {
            let entry: Entry<Box<RawValue>> = entry.unwrap();
            assert_eq!((entry.0.as_str(), entry.1), (key, 1));
        }
        let entry: Entry<Option<Box<RawValue>>> = from_str(text).unwrap();
        assert_eq!(entry.0.unwrap().as_str(), key);
    }
    let doc = Document::parse(r#"{"a": 1}"#).unwrap();
    let error = from_value::<Entry<&RawValue>>(&doc).unwrap_err();
    assert!(error.to_string().contains("Box<RawValue>"), "{error}");
}

/// A deserializer that passes the question on who it is, and hands on a text of its own.
struct Forger<'a> {
    inner: Deserializer<'a>,
    text: &'static [u8],
    is_borrowed: bool,
}

impl<'de> SerdeDeserializer<'de> for Forger<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.is_borrowed {
            visitor.visit_borrowed_bytes(self.text)
        } else {
            visitor.visit_bytes(self.text)
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

#[test]
fn a_wrapper_with_a_text_of_its_own_gives_no_raw_value_that_is_no_json() {
    let doc = Document::parse("1").unwrap();
    for text in [&b"[1"[..], b"", b"\xff", b"a", b"1 2"] {
        for is_borrowed in [true, false] {
            let forger = || Forger {
                inner: Deserializer::new(&doc),
                text,
                is_borrowed,
            };
            assert!(Box::<RawValue>::deserialize(forger()).is_err(), "{text:?}");
            assert!(<&RawValue>::deserialize(forger()).is_err(), "{text:?}");
        }
    }
    let forger = Forger {
        inner: Deserializer::new(&doc),
        text: b" [2] ",
        is_borrowed: true,
    };
    assert_eq!(<&RawValue>::deserialize(forger).unwrap().as_str(), "[2]");
}

/// A deserializer that passes the question on, and shows whatever a type asks for as what it is.
struct Plain<'a>(Deserializer<'a>);

impl<'de> SerdeDeserializer<'de> for Plain<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.0.deserialize_any(visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }

    fn is_human_readable(&self) -> bool {
        self.0.is_human_readable()
    }
}

#[test]
fn a_string_with_json_in_it_is_never_taken_for_the_json() {
    let doc = Document::parse(r#""[12]""#).unwrap();
    let owned = Box::<RawValue>::deserialize(Plain(Deserializer::new(&doc))).unwrap_err();
    assert_eq!(format!("{owned:#}"), "expected a JSON value, found a string");
    let borrowed = <&RawValue>::deserialize(Plain(Deserializer::new(&doc))).unwrap_err();
    assert_eq!(format!("{borrowed:#}"), "expected a part of a document, found a string");
    assert_eq!(Box::<RawValue>::deserialize(Deserializer::new(&doc)).unwrap().as_str(), r#""[12]""#);
}

#[test]
fn a_wrapper_that_passes_the_question_on_keeps_the_text() {
    let doc = Document::parse(holder(SPELLED)).unwrap();
    let mut track = Track::new();
    let read = Owning::deserialize(serde_path_to_error::Deserializer::new(Deserializer::new(&doc), &mut track)).unwrap();
    assert_eq!(read.held.as_str(), SPELLED);
    let borrowed: Borrowing<'_> = serde_path_to_error::deserialize(Deserializer::new(&doc)).unwrap();
    assert_eq!(borrowed.held.as_str(), SPELLED);
    let mut track = Track::new();
    let written = read.serialize(serde_path_to_error::Serializer::new(Serializer::new(), &mut track)).unwrap();
    assert_eq!(written.to_string(), holder(WRITTEN));
}

/// A deserializer that answers yes itself.
struct Reader<'a>(Deserializer<'a>);

impl<'de> SerdeDeserializer<'de> for Reader<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.0.deserialize_any(visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

#[test]
fn a_wrapper_that_answers_itself_has_the_value() {
    let raw: Box<RawValue> = SPELLED.to_owned().try_into().unwrap();
    let value: Value = raw.serialize(Wrapper::<_, true> { inner: Serializer::new() }).unwrap();
    assert_eq!(value.to_string(), WRITTEN);
    // The wrapper is around the outermost value alone, so a number inside of it keeps its spelling.
    for (json, expected) in [("1.50", "1.5"), (r#""\u0041""#, r#""A""#), ("[ 1.50, null ]", "[1.50,null]")] {
        let doc = Document::parse(json).unwrap();
        let read = Box::<RawValue>::deserialize(Reader(Deserializer::new(&doc))).unwrap();
        assert_eq!(read.as_str(), expected);
    }
}

#[test]
fn an_error_has_the_place_in_the_document() {
    #[derive(Deserialize, Debug)]
    struct Strict {
        #[expect(dead_code, reason = "only its type matters")]
        held: Vec<Box<RawValue>>,
    }

    let error = from_str::<Strict>("{\n \"held\": 1}").unwrap_err();
    assert_eq!(error.location().map(|at| (at.line(), at.column())), Some((2, 10)));
    let error = from_str::<Owning>("{\n \"held\": [1,]}").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Parse);
    // A seed is what a wrapper of another crate reads through.
    let raw = PhantomData::<Box<RawValue>>.deserialize(Deserializer::new(&parse("[1 , 2]"))).unwrap();
    assert_eq!(raw.as_str(), "[1,2]");
}
