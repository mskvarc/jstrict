//! The attributes of serde that change how data flows, in one model.

use std::{borrow::Cow, collections::BTreeMap};

use jstrict::{Document, NumberBuf, Object, Value, from_value, json, to_string};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

use crate::{LONG, refused};

/// A struct of another crate, which has no `Deserialize`.
#[derive(Debug, PartialEq)]
struct Span {
    from: u32,
    to: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Span")]
struct SpanDefinition {
    from: u32,
    to: u32,
}

/// A price, which a model has in cents and its JSON as a decimal.
#[derive(Debug, PartialEq)]
struct Cents(u64);

mod decimal {
    use super::{Cents, Deserialize, Deserializer, NumberBuf, Serialize, Serializer, de, ser};

    pub(super) fn serialize<S: Serializer>(price: &Cents, serializer: S) -> Result<S::Ok, S::Error> {
        let text = format!("{}.{:02}", price.0 / 100, price.0 % 100);
        text.parse::<NumberBuf>().map_err(ser::Error::custom)?.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Cents, D::Error> {
        let price = NumberBuf::deserialize(deserializer)?;
        let cents = format!("{price}e2").parse::<NumberBuf>().map_err(de::Error::custom)?;
        cents.to_u64().map(Cents).ok_or_else(|| de::Error::custom("parts of a cent"))
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(transparent)]
struct Name(String);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(try_from = "u8", into = "u8")]
struct Percent(u8);

impl TryFrom<u8> for Percent {
    type Error = String;

    fn try_from(percent: u8) -> Result<Percent, String> {
        if percent <= 100 {
            Ok(Percent(percent))
        } else {
            Err(format!("{percent} percent is more than all"))
        }
    }
}

impl From<Percent> for u8 {
    fn from(percent: Percent) -> u8 {
        percent.0
    }
}

impl Clone for Percent {
    fn clone(&self) -> Percent {
        Percent(self.0)
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Tagged {
    FlatRate { price: u32 },
    Free,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "t", content = "c")]
enum Adjacent {
    Number(NumberBuf),
    Pair(u8, u8),
    Nothing,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Flag(bool),
    Count(u64),
    Text(String),
    List(Vec<Untagged>),
    Other { id: u8 },
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Address {
    city: String,
    zip: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Order<'a> {
    #[serde(rename = "@id")]
    id: &'a str,
    #[serde(borrow)]
    note: Cow<'a, str>,
    exact: NumberBuf,
    #[serde(with = "decimal")]
    total: Cents,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<Name>,
    #[serde(default = "one")]
    quantity: u32,
    #[serde(alias = "discount")]
    reduction: Percent,
    #[serde(with = "SpanDefinition")]
    lines: Span,
    delivery: Tagged,
    size: Adjacent,
    extra: Vec<Untagged>,
    #[serde(skip)]
    cache: Option<u8>,
    #[serde(flatten)]
    address: Address,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

fn one() -> u32 {
    1
}

/// The members of an order in the order in which `Order` writes them.
fn order_text() -> String {
    [
        r#"{"@id":"a7","note":"\"é\"","exact":"#,
        LONG,
        r#","total":10.50,"tags":["new"],"quantity":1,"reduction":15,"lines":{"from":1,"to":2},"#,
        r#""delivery":{"kind":"flat-rate","price":3},"size":{"t":"Number","c":1.50},"#,
        r#""extra":[true,7,"x",[false,[]],{"id":1}],"city":"Turin","zip":null,"#,
        r#""more":{"$serde_json::private::Number":"7","list":[1,2.5,null]}}"#,
    ]
    .concat()
}

#[test]
fn a_model_with_every_attribute_goes_there_and_back() {
    let text = order_text();
    let doc = Document::parse(&text).unwrap();
    let order: Order<'_> = from_value(&doc).unwrap();
    assert_eq!(
        (order.id, &*order.note, order.exact.as_str(), &order.total),
        ("a7", "\"é\"", LONG, &Cents(1050))
    );
    assert_eq!((order.quantity, &order.lines, order.cache), (1, &Span { from: 1, to: 2 }, None));
    assert_eq!(order.delivery, Tagged::FlatRate { price: 3 });
    assert_eq!(order.size, Adjacent::Number("1.50".parse().unwrap()));
    assert_eq!(
        order.address,
        Address {
            city: "Turin".into(),
            zip: None
        }
    );
    assert_eq!(order.rest.keys().collect::<Vec<_>>(), ["more"]);
    assert_eq!(to_string(&order).unwrap(), text);
}

#[test]
fn the_other_shapes_of_the_model_are_read_too() {
    let mut order = Value::parse(order_text()).unwrap();
    let fields = order.as_object_mut().unwrap();
    fields.remove_all("tags");
    fields.remove_all("zip");
    fields.rename_key("reduction", "discount");
    fields.remove_all("quantity");
    fields.insert("delivery", json!({"kind": "free"}));
    fields.insert("size", json!({"c": [1, 2], "t": "Pair"}));
    let read: Order<'_> = from_value(&order).unwrap();
    assert_eq!((read.tags.len(), read.quantity, &read.reduction), (0, 1, &Percent(15)));
    assert_eq!((&read.delivery, &read.size), (&Tagged::Free, &Adjacent::Pair(1, 2)));
    let nothing: Adjacent = from_value(&json!({"t": "Nothing"})).unwrap();
    assert_eq!(nothing, Adjacent::Nothing);
}

#[test]
fn a_model_refuses_what_an_attribute_rules_out() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Closed {
        a: u8,
    }

    refused::<Closed>(r#"{"a":1,"b":2}"#);
    assert!(refused::<Percent>("101").contains("more than all"));
    refused::<Tagged>(r#"{"kind":"other"}"#);
    refused::<Tagged>("{}");
    refused::<Adjacent>(r#"{"t":"Pair","c":[1]}"#);
    refused::<Untagged>("null");
}

#[test]
fn a_function_of_deserialize_with_reads_the_exact_number() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct Digits(#[serde(deserialize_with = "digits")] usize);

    fn digits<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
        let number = NumberBuf::deserialize(deserializer)?;
        number
            .as_str()
            .split_once('.')
            .map(|(_, fraction)| fraction.len())
            .ok_or_else(|| de::Error::custom("no fraction"))
    }

    assert_eq!(from_value::<Digits>(&Value::parse(LONG).unwrap()).unwrap(), Digits(35));
    assert_eq!(refused::<Digits>("1"), "no fraction");
}

#[test]
fn an_object_is_flattened_with_its_order_and_its_duplicates() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Entity {
        id: u8,
        #[serde(flatten)]
        rest: Object,
    }

    let text = r#"{"id":1,"b":2,"a":3,"b":4}"#;
    let entity: Entity = from_value(&Document::parse(text).unwrap()).unwrap();
    assert_eq!(entity.rest.to_string(), r#"{"b":2,"a":3,"b":4}"#);
    assert_eq!(to_string(&entity).unwrap(), text);
}
