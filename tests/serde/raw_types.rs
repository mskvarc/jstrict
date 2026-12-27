//! The types of other crates that keep the text of a document.
//!
//! Their names are private to those crates, so a release can change them. Then these tests fail, and `to_value` gives an
//! error.

use jstrict::{ErrorKind, to_value};
use serde::Serialize;
use serde_json::{Number, value::RawValue};
use toml::value::Datetime;

use crate::LONG;

#[derive(Serialize)]
struct Holder<T> {
    held: T,
}

/// The text of a value that holds `content`.
fn held(content: impl Serialize) -> String {
    let value = to_value(&Holder { held: content }).unwrap();
    value.get_required("held").unwrap().to_string()
}

#[test]
fn a_number_of_serde_json_keeps_its_digits() {
    assert_eq!(held(serde_json::from_str::<Number>(LONG).unwrap()), LONG);
    let text = format!(r#"{{"a":[{LONG},1.50],"b":-0}}"#);
    assert_eq!(held(serde_json::from_str::<serde_json::Value>(&text).unwrap()), text);
}

#[test]
fn a_raw_value_of_serde_json_is_the_json_that_it_holds() {
    let raw = RawValue::from_string(format!("[ {LONG}, 1.50 ]")).unwrap();
    assert_eq!(held(&raw), format!("[{LONG},1.50]"));
    let one: &RawValue = serde_json::from_str(r#"{"a":1,"a":"\u0041"}"#).unwrap();
    assert_eq!(held(one), r#"{"a":1,"a":"A"}"#);
    // A value of each other kind alone.
    for (text, expected) in [
        (r#" "a\u0062\/" "#, r#""ab/""#),
        (" -1.50E+2 ", "-1.50E+2"),
        (" null", "null"),
        ("false ", "false"),
        ("{ }", "{}"),
    ] {
        assert_eq!(held(RawValue::from_string(text.to_owned()).unwrap()), expected);
    }
}

#[test]
fn a_raw_value_that_jstrict_refuses_is_an_error() {
    // serde_json does not look at the escapes of a text that it keeps.
    let raw = RawValue::from_string(String::from(r#""\ud800""#)).unwrap();
    let error = to_value(&raw).unwrap_err();
    assert_eq!((error.kind(), error.location()), (ErrorKind::Serde, None));
}

#[cfg(all(target_endian = "little", target_pointer_width = "64"))]
#[test]
fn the_raw_types_of_sonic_rs_keep_the_text() {
    use sonic_rs::{LazyValue, OwnedLazyValue, RawNumber};

    assert_eq!(held(sonic_rs::from_str::<RawNumber>(LONG).unwrap()), LONG);
    assert_eq!(held(sonic_rs::from_str::<LazyValue<'_>>(r#"{"x":1.50}"#).unwrap()), r#"{"x":1.50}"#);
    assert_eq!(held(sonic_rs::from_str::<OwnedLazyValue>("[1.50]").unwrap()), "[1.50]");
}

#[test]
fn any_other_private_name_is_an_error() {
    #[derive(Serialize)]
    #[serde(rename = "$other::private::Date")]
    struct Struct {
        date: &'static str,
    }

    #[derive(Serialize)]
    #[serde(rename = "$other::private::Raw")]
    struct Newtype(&'static str);

    #[derive(Serialize)]
    #[serde(rename = "$other::Pair")]
    struct Tuple(u8, u8);

    #[derive(Serialize)]
    #[serde(rename = "$other::Nothing")]
    struct Unit;

    assert!(to_value(&Tuple(1, 2)).unwrap_err().to_string().contains("$other::Pair"));
    assert_eq!(to_value(&Unit).unwrap_err().kind(), ErrorKind::Serde);
    assert_eq!(to_value(&Struct { date: "2026-12-25" }).unwrap_err().kind(), ErrorKind::Serde);
    assert_eq!(to_value(&Newtype("(1)")).unwrap_err().kind(), ErrorKind::Serde);
    let date: Datetime = "1979-05-27".parse().unwrap();
    let error = to_value(&date).unwrap_err();
    assert!(error.to_string().contains("$__toml_private_Datetime"), "{error}");
}

#[test]
fn a_known_name_with_another_content_is_an_error() {
    #[derive(Serialize)]
    #[serde(rename = "$serde_json::private::Number")]
    struct Two {
        a: &'static str,
        b: &'static str,
    }

    #[derive(Serialize)]
    #[serde(rename = "$serde_json::private::RawValue")]
    struct NoText {
        a: u8,
    }

    #[derive(Serialize)]
    #[serde(rename = "jstrict::Value")]
    struct NoJson(&'static str);

    assert_eq!(to_value(&Two { a: "1", b: "2" }).unwrap_err().kind(), ErrorKind::Serde);
    assert_eq!(to_value(&NoText { a: 1 }).unwrap_err().kind(), ErrorKind::Serde);
    assert_eq!(to_value(&NoJson("[1")).unwrap_err().kind(), ErrorKind::Serde);
}
