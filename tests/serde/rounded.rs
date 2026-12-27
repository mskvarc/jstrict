//! JSON that the formats of other crates may round, because the type says so.

use jstrict::{Array, Number, NumberBuf, Object, Rounded, Value, ValueRef, from_str, json, to_string};
use serde::{Serialize, de::DeserializeOwned};

/// What `serde_json`, TOML and YAML read for the member `a` of the same document.
fn read<T: DeserializeOwned>(number: &str) -> [T; 3] {
    /// The document.
    #[derive(serde::Deserialize)]
    struct Outer<T> {
        a: T,
    }
    let json: Outer<T> = serde_json::from_str(&format!("{{\"a\":{number}}}")).unwrap();
    let toml: Outer<T> = toml::from_str(&format!("a = {number}")).unwrap();
    let yaml: Outer<T> = serde_yaml_ng::from_str(&format!("a: {number}")).unwrap();
    [json.a, toml.a, yaml.a]
}

/// What `serde_json` writes for the value and for its text in YAML.
fn written(value: &impl Serialize) -> [String; 2] {
    [
        serde_json::to_string(value).unwrap(),
        serde_yaml_ng::to_string(value).unwrap().trim_end().to_owned(),
    ]
}

#[test]
fn a_decimal_from_another_format_becomes_the_number_that_the_format_gives() {
    for number in ["2.5", "-0.1", "1e-7", "7", "-7"] {
        let expected: Value = number.parse().unwrap();
        for value in read::<Rounded<Value>>(number) {
            assert_eq!(*value.get(), expected, "{number}");
        }
        for value in read::<Rounded<NumberBuf>>(number) {
            assert_eq!(Value::from(value.into_inner()), expected, "{number}");
        }
    }
    let nested = "{\"a\": [2.5, {\"b\": 0.1}], \"c\": null}";
    let object: Rounded<Object> = serde_yaml_ng::from_str(nested).unwrap();
    assert_eq!(object.get().to_string(), r#"{"a":[2.5,{"b":0.1}],"c":null}"#);
    let array: Rounded<Array> = serde_yaml_ng::from_str("[2.5]").unwrap();
    assert_eq!(array.into_inner().to_string(), "[2.5]");
    assert!(serde_yaml_ng::from_str::<Rounded<Array>>("{}").is_err());
    assert!(serde_yaml_ng::from_str::<Rounded<NumberBuf>>("\"2.5\"").is_err());
}

#[test]
fn a_long_number_goes_to_another_format_as_the_nearest_double() {
    for (number, double) in [
        ("21.6666666666666667", 21.666_666_666_666_668_f64),
        ("1000000000000000000000000000000000000000", 1e39),
        ("0.10000000000000000001", 0.1),
        ("1e-400", 0.0),
    ] {
        let value: Value = number.parse().unwrap();
        let buf: NumberBuf = number.parse().unwrap();
        let borrowed: &Number = &buf;
        let expected = written(&double);
        assert_eq!(written(&Rounded::new(value.clone())), expected, "{number}");
        assert_eq!(written(&Rounded::new(ValueRef::from(&value))), expected, "{number}");
        assert_eq!(written(&Rounded::new(borrowed)), expected, "{number}");
        assert_eq!(written(&Rounded::new(buf.clone())), expected, "{number}");
    }
    for number in [
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775808",
        "-123456789012345678901234567890",
        "340282366920938463463374607431768211455",
    ] {
        let value: Value = number.parse().unwrap();
        assert_eq!(serde_json::to_string(&Rounded::new(value.clone())).unwrap(), number);
        assert_eq!(written(&Rounded::new(value.clone())), written(&value));
    }
    assert!(serde_json::to_string(&Rounded::new(json!([[1e300]]))).is_ok());
    assert!(serde_json::to_string(&Rounded::new("1e999".parse::<Value>().unwrap())).is_err());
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
