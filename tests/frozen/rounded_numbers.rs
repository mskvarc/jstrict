//! JSON that another format may round, because the type says so.

use jstrict::{NumberBuf, Rounded, Value, ValueRef, from_str, to_string};
use serde::{
    Deserialize,
    Serialize,
    de::value::{Error, F64Deserializer, MapDeserializer, SeqDeserializer, StrDeserializer},
};
use std::fmt;

/// Shows what a text format gets, by the serializer that serde has for a formatter.
struct Shown<T>(T);

impl<T: Serialize> fmt::Display for Shown<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.serialize(f)
    }
}

/// What a text format gets for the number, or `None` if it's refused.
fn written(value: impl Serialize) -> Option<String> {
    use std::fmt::Write as _;
    let mut text = String::new();
    write!(text, "{}", Shown(value)).ok().map(|()| text)
}

#[test]
fn a_decimal_from_another_text_format_is_read_as_it_comes() {
    let decimal = || F64Deserializer::<Error>::new(2.5);
    assert!(Value::deserialize(decimal()).is_err() && NumberBuf::deserialize(decimal()).is_err());
    let value: Rounded<Value> = Rounded::deserialize(decimal()).unwrap();
    assert_eq!(value.get().to_string(), "2.5");
    let number: Rounded<NumberBuf> = Rounded::deserialize(decimal()).unwrap();
    assert_eq!(number.into_inner().as_str(), "2.5");
    let items = SeqDeserializer::<_, Error>::new([0.1, -7.0].into_iter());
    let list: Rounded<Value> = Rounded::deserialize(items).unwrap();
    assert_eq!(list.into_inner().to_string(), "[0.1,-7]");
    assert!(Rounded::<NumberBuf>::deserialize(StrDeserializer::<Error>::new("2.5")).is_err());
    assert!(Rounded::<Value>::deserialize(F64Deserializer::<Error>::new(f64::NAN)).is_err());
}

#[test]
fn a_number_that_no_rust_number_stands_for_is_written_as_the_nearest_double() {
    for (number, expected) in [
        ("21.6666666666666667", Some("21.666666666666668")),
        ("0.10000000000000000001", Some("0.1")),
        ("18446744073709551615", Some("18446744073709551615")),
        ("-9223372036854775808", Some("-9223372036854775808")),
        ("18446744073709551616", Some("18446744073709551616")),
        ("-9223372036854775809", Some("-9223372036854775809")),
        ("340282366920938463463374607431768211455", Some("340282366920938463463374607431768211455")),
        // One more than 128 bits hold.
        ("340282366920938463463374607431768211456", Some("340282366920938500000000000000000000000")),
        ("1e-400", Some("0")),
        ("1e999", None),
    ] {
        let (value, buf): (Value, NumberBuf) = (number.parse().unwrap(), number.parse().unwrap());
        for text in [
            written(Rounded::new(ValueRef::from(&value))),
            written(Rounded::new(&*buf)),
            written(Rounded::new(value)),
            written(Rounded::new(buf)),
        ] {
            assert_eq!(text.as_deref(), expected, "{number}");
        }
    }
    assert!(written("21.6666666666666667".parse::<Value>().unwrap()).is_none());
}

/// `serde_json` hands over a number as a map if it keeps the text. Any other map that looks like it comes from the document.
#[test]
fn an_object_of_the_document_passes_for_a_number_only_if_it_is_one() {
    const NUMBER: &str = "$serde_json::private::Number";
    let read = |members: &[(&str, &str)]| {
        let members = MapDeserializer::<_, Error>::new(members.iter().copied());
        Rounded::<Value>::deserialize(members).map(|value| value.get().to_string())
    };
    assert_eq!(read(&[(NUMBER, "7.50")]).as_deref(), Ok("7.50"));
    assert_eq!(read(&[("a", "7.50")]).as_deref(), Ok(r#"{"a":"7.50"}"#));
    for members in [
        &[(NUMBER, r#"[1,{"admin":true}]"#)][..],
        &[("$serde_json::private::RawValue", r#"{"admin":true}"#)],
        &[("$serde_json::private::anything", "1")],
        &[("a", "1"), (NUMBER, "7")],
        &[(NUMBER, "7"), ("a", "1")],
        &[(NUMBER, "7"), (NUMBER, "8")],
    ] {
        assert!(read(members).is_err(), "{members:?}");
    }
}

#[test]
fn between_two_sides_that_are_jstrict_every_digit_survives() {
    for text in ["21.66666666666666670", "[1e999,{\"a\":-0.0}]", "123456789012345678901234567890"] {
        let value: Rounded<Value> = from_str(text).unwrap();
        assert_eq!(value.get().to_string(), text);
        assert_eq!(to_string(&value).unwrap(), text);
        assert_eq!(to_string(&Rounded::new(ValueRef::from(value.get()))).unwrap(), text);
    }
    let number: Rounded<NumberBuf> = from_str("1.50").unwrap();
    assert_eq!((number.get().as_str(), to_string(&number).unwrap().as_str()), ("1.50", "1.50"));
}
