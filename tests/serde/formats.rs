//! Numbers in the formats of other crates.
//!
//! Another format gets a number of Rust or an error, and never a rounded one. What it writes is compared with what it
//! writes for the numbers of Rust themselves, so nothing of jstrict can show in it. What it reads arrives if it is what the
//! document holds, and is an error if it may be rounded.

use std::collections::BTreeMap;

use jstrict::{Array, NumberBuf, Value, json};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{LONG, parse};

/// The names of the formats, in the order of [`written`].
const FORMATS: [&str; 6] = ["serde_json", "TOML", "YAML", "RON", "CBOR", "MessagePack"];

/// What each format writes for `value`, or its error.
fn written(value: &impl Serialize) -> [Result<Vec<u8>, String>; 6] {
    /// The error as its text.
    fn text<T: Into<Vec<u8>>>(result: Result<T, impl ToString>) -> Result<Vec<u8>, String> {
        result.map(Into::into).map_err(|error| error.to_string())
    }

    let mut cbor = Vec::new();
    [
        text(serde_json::to_string(value)),
        text(toml::to_string(value)),
        text(serde_yaml_ng::to_string(value)),
        text(ron::to_string(value)),
        text(ciborium::into_writer(value, &mut cbor).map(|()| cbor)),
        text(rmp_serde::to_vec_named(value)),
    ]
}

/// A type with numbers of any kind, those of the crate or those of Rust.
#[derive(Serialize)]
struct Reading<I, F, L, M> {
    integer: I,
    decimal: F,
    integers: L,
    decimals: M,
}

/// Checks that each format writes the numbers of the crate as it writes those of Rust, alone and inside of a value.
fn assert_plain<I: Serialize + Copy, F: Serialize + Copy>(integer: (&str, I), decimal: (&str, F)) {
    let ours: Reading<NumberBuf, NumberBuf, Value, Array> = Reading {
        integer: integer.0.parse().unwrap(),
        decimal: decimal.0.parse().unwrap(),
        integers: parse(&format!("[{}]", integer.0)),
        decimals: Array::from([parse(decimal.0)]),
    };
    let plain = Reading {
        integer: integer.1,
        decimal: decimal.1,
        integers: vec![integer.1],
        decimals: vec![decimal.1],
    };
    for ((ours, plain), format) in written(&ours).into_iter().zip(written(&plain)).zip(FORMATS) {
        assert!(plain.is_ok(), "{format}: {plain:?}");
        assert_eq!(ours, plain, "{format}");
    }
}

#[test]
fn every_format_gets_plain_numbers() {
    assert_plain(("5", 5), ("2.5", 2.5));
    assert_plain(("-5", -5), ("10.50", 10.5));
    assert_plain(("0", 0), ("-0", -0.0));
    assert_plain(("9223372036854775807", i64::MAX), ("1e30", 1e30));
    assert_plain(("-9223372036854775808", i64::MIN), ("1E2", 100.0));
}

/// What each format writes for `number` in a field of a type, or its error.
fn written_field(number: impl Serialize) -> [Result<Vec<u8>, String>; 6] {
    written(&BTreeMap::from([("number", number)]))
}

#[test]
fn a_number_that_no_number_of_rust_stands_for_is_an_error_that_names_it() {
    for number in [
        LONG,
        "1.00000000000000000001",
        "1e400",
        "-1e400",
        "1e-400",
        "340282366920938463463374607431768211456",
    ] {
        for (result, format) in written_field(parse(number)).into_iter().zip(FORMATS) {
            let error = result.expect_err(format);
            assert!(error.contains(number), "{format}: {error}");
        }
    }
}

/// RON has no such integers unless a feature asks for them, and refuses them.
#[test]
fn an_integer_of_128_bits_goes_out_as_one() {
    let positive = (written_field(parse("18446744073709551617")), written_field(18_446_744_073_709_551_617_u128));
    let negative = (written_field(parse("-9223372036854775809")), written_field(-9_223_372_036_854_775_809_i128));
    for (ours, plain) in [positive, negative] {
        assert_eq!(ours, plain);
        for (result, format) in ours.iter().zip(FORMATS) {
            assert_eq!(result.is_ok(), format != "RON", "{format}: {result:?}");
        }
    }
}

#[test]
fn a_value_of_serde_json_refuses_what_it_would_round() {
    let long = parse(&format!("[{LONG}]"));
    assert!(serde_json::to_value(&long).unwrap_err().to_string().contains(LONG));
    assert_eq!(serde_json::to_value(parse("[10.50,7]")).unwrap(), serde_json::json!([10.5, 7]));
    // The way through the text keeps every digit, because `serde_json` has the feature `arbitrary_precision` here.
    let through_text: serde_json::Value = serde_json::from_str(&long.to_string()).unwrap();
    assert_eq!(through_text.to_string(), long.to_string());
}

#[cfg(all(target_endian = "little", target_pointer_width = "64"))]
#[test]
fn sonic_rs_gets_plain_numbers_or_an_error() {
    use sonic_rs::LazyValue;

    let long = parse(&format!("[{LONG}]"));
    assert_eq!(sonic_rs::to_string(&parse("[10.50,7,-0]")).unwrap(), "[10.5,7,-0.0]");
    assert!(sonic_rs::to_string(&long).unwrap_err().to_string().contains(LONG));
    let text = long.to_string();
    let through_text: LazyValue<'_> = sonic_rs::from_str(&text).unwrap();
    assert_eq!(sonic_rs::to_string(&through_text).unwrap(), text);
}

/// A type with one field, because a document of TOML is a table.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Field<T> {
    field: T,
}

/// What each text format reads into the field of a type, for the JSON text `json` of the field.
fn read_as_text<T: DeserializeOwned>(json: &str) -> Vec<(&'static str, Result<T, String>)> {
    /// The field, or the error as its text.
    fn field<T>(result: Result<Field<T>, impl ToString>) -> Result<T, String> {
        result.map(|value| value.field).map_err(|error| error.to_string())
    }

    let object = format!(r#"{{"field": {json}}}"#);
    Vec::from([
        ("YAML", field(serde_yaml_ng::from_str(&object))),
        ("TOML", field(toml::from_str(&format!("field = {}", json.replace(':', " = "))))),
        ("RON", field(ron::from_str(&format!("(field: {json})")))),
        ("serde_json", field(serde_json::from_str(&object))),
        #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
        ("sonic-rs", field(sonic_rs::from_str(&object))),
    ])
}

#[test]
fn a_text_format_gives_everything_but_decimals() {
    let json = format!(r#"[{{"a": "b"}}, true, [], -7, {}]"#, i64::MAX);
    for (format, read) in read_as_text::<Value>(&json) {
        assert_eq!(read, Ok(parse(&json)), "{format}");
    }
    assert_eq!(serde_json::from_str::<Value>("[null]").unwrap(), json!([null]));
    // RON shows the wrappers of Rust, which JSON does not have.
    assert_eq!(ron::from_str::<Value>("[Some(1), None, ()]").unwrap(), json!([1, null, null]));
    assert_eq!(
        serde_yaml_ng::from_str::<Value>("[null, 18446744073709551615]").unwrap(),
        json!([null, 18_446_744_073_709_551_615])
    );
}

#[test]
fn a_decimal_from_a_text_format_is_an_error_that_says_what_to_do() {
    for number in ["1.5", LONG] {
        for (format, read) in read_as_text::<Value>(number) {
            assert!(read.unwrap_err().contains("read the JSON text with jstrict"), "{format}");
        }
        for (format, read) in read_as_text::<NumberBuf>(number) {
            assert!(read.unwrap_err().contains("read the JSON text with jstrict"), "{format}");
        }
    }
}

#[test]
fn a_private_key_of_serde_json_in_the_data_of_a_text_format_is_an_error() {
    let text = r#"{"$serde_json::private::Number": "7"}"#;
    assert!(serde_json::from_str::<Value>(text).is_err());
    assert!(serde_yaml_ng::from_str::<Value>(text).is_err());
    assert_eq!(jstrict::from_str::<Value>(text).unwrap(), parse(text));
}

/// Only the private keys of `serde_json` and toml are an error. JSON Schema and JSON-LD have others with a dollar sign.
#[test]
fn any_other_key_with_a_dollar_sign_is_a_key() {
    let text = r##"{"$":"a","$id":"b","$ref":"#/c","$schema":{"$serde_json":"d","$serde":["e"]},"$__toml":"f","a$b":"g"}"##;
    let value = parse(text);
    assert_eq!(serde_json::from_str::<Value>(text).unwrap().to_string(), text);
    assert_eq!(serde_yaml_ng::from_str::<Value>(text).unwrap().to_string(), text);
    assert_eq!(ron::from_str::<Value>(&ron::to_string(&value).unwrap()).unwrap(), value);
    assert_eq!(toml::from_str::<Value>(&toml::to_string(&value).unwrap()).unwrap(), value);
    assert_eq!(through_bytes(&value), [Ok(value.clone()), Ok(value)]);
}

/// toml gives a map with a private key in place of a date.
#[test]
fn a_date_of_toml_is_no_value() {
    for error in [
        toml::from_str::<Value>("d = 1979-05-27").unwrap_err(),
        toml::from_str::<Value>("d = [07:32:00]").unwrap_err(),
    ] {
        assert!(error.to_string().contains("date"), "{error}");
    }
    let text = r#"{"$__toml_private_datetime":"1979-05-27"}"#;
    assert_eq!(jstrict::from_str::<Value>(text).unwrap(), parse(text));
}

/// What CBOR and `MessagePack` make of `value` when they write it and read it into `T`.
fn through_bytes<T: DeserializeOwned>(value: &impl Serialize) -> [Result<T, String>; 2] {
    let mut cbor = Vec::new();
    ciborium::into_writer(value, &mut cbor).unwrap();
    [
        ciborium::from_reader(&*cbor).map_err(|error| error.to_string()),
        rmp_serde::from_slice(&rmp_serde::to_vec_named(value).unwrap()).map_err(|error| error.to_string()),
    ]
}

#[test]
fn a_binary_format_gives_every_number_that_it_holds() {
    let value = parse(r#"{"a":[1.5,0.1,-7,18446744073709551615,null,true,"b"],"c":{"d":1e30}}"#);
    assert_eq!(through_bytes(&value), [Ok(value.clone()), Ok(value)]);
    let numbers: [NumberBuf; 2] = ["10.50", "-0"].map(|text| text.parse().unwrap());
    for read in through_bytes::<Vec<NumberBuf>>(&numbers) {
        assert_eq!(read.unwrap().iter().map(|number| number.as_str()).collect::<Vec<_>>(), ["10.5", "-0"]);
    }
    assert_eq!(through_bytes::<Value>(&Some(0.1_f64)), [Ok(json!(0.1)), Ok(json!(0.1))]);
    // MessagePack has singles, whose shortest text is that of the type.
    assert_eq!(rmp_serde::from_slice::<Value>(&rmp_serde::to_vec(&0.1_f32).unwrap()).unwrap(), json!(0.1));
}

#[test]
fn a_binary_format_can_hold_what_json_does_not() {
    for read in through_bytes::<Value>(&f64::NAN) {
        assert!(read.is_err());
    }
    let bytes = ciborium::Value::Bytes(vec![b'7']);
    for read in through_bytes::<Value>(&bytes) {
        assert!(read.unwrap_err().contains("a JSON value"));
    }
    assert_eq!(through_bytes::<NumberBuf>(&bytes).map(|read| read.is_err()), [true, true]);
    assert_eq!(through_bytes::<Value>(&BTreeMap::from([(7, 1)])).map(|read| read.is_err()), [true, true]);
}

#[test]
fn a_string_is_no_number_in_any_format() {
    for (format, read) in read_as_text::<NumberBuf>(r#""7""#) {
        assert!(read.is_err(), "{format}");
    }
    assert_eq!(through_bytes::<NumberBuf>(&"7").map(|read| read.is_err()), [true, true]);
}

#[test]
fn a_type_of_another_crate_gets_plain_numbers_or_an_error() {
    let value = parse(r#"{"a":[1.50,7,-0,null],"b":"c"}"#);
    let read: serde_json::Value = jstrict::from_value(&value).unwrap();
    assert_eq!(read, serde_json::json!({"a": [1.5, 7, -0.0, null], "b": "c"}));
    let yaml = serde_yaml_ng::from_str::<serde_yaml_ng::Value>("{a: [1.5, 7, -0.0, null], b: c}").unwrap();
    assert_eq!(jstrict::from_value::<serde_yaml_ng::Value>(&value).unwrap(), yaml);
    for number in [LONG, "1.00000000000000000001", "1e400"] {
        assert!(jstrict::from_str::<serde_json::Value>(number).is_err(), "{number}");
    }
    let long: serde_json::Value = jstrict::from_str("18446744073709551617").unwrap();
    assert_eq!(long.to_string(), "18446744073709551617");
    assert!(jstrict::from_str::<serde_json::Value>(LONG).unwrap_err().to_string().contains(LONG));
}
