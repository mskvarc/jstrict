//! What counts as the same event, and what a value is made of.

use super::{Event, Number, any_number, depth, repeats_a_key};
use crate::reference::read;

/// The events of a text.
fn events(text: &str) -> Vec<Event> {
    read(text.as_bytes()).unwrap().events
}

/// Whether a parser may keep `kept` of a number that is written as `text`.
fn may_keep(kept: Number, text: &str) -> bool {
    Event::Number(kept).agrees_with(&Event::Number(Number::Text(text.to_owned())))
}

#[test]
fn a_number_agrees_with_every_text_of_its_value_and_no_other() {
    let text = |text: &str| Number::Text(text.to_owned());
    let respelled = |text: &str| Number::Respelled(text.to_owned());
    let kept = [
        (text("1E2"), "1E2"),
        (respelled("1e+2"), "1E2"),
        (respelled("1e+2"), "1e+2"),
        (respelled("1.50e-2"), "1.50E-2"),
        (respelled("1.50"), "1.50"),
        (Number::Integer(-7), "-7"),
        (Number::Integer(0), "-0"),
        (Number::Float(100.0), "1E2"),
        (Number::Float(0.1), "0.1000000000000000055"),
    ];
    for (kept, text) in kept {
        assert!(may_keep(kept.clone(), text), "{kept:?} for {text}");
    }
    let lost = [
        (text("1e2"), "1E2"),
        (respelled("1E2"), "1E2"),
        (respelled("1e+2"), "1e-2"),
        (respelled("1.5"), "1.50"),
        (Number::Integer(7), "-7"),
        (Number::Integer(100), "1E2"),
        (Number::Float(0.1), "0.1000000000000001"),
    ];
    for (kept, text) in lost {
        assert!(!may_keep(kept.clone(), text), "{kept:?} for {text}");
    }
}

#[test]
fn other_events_agree_only_with_themselves() {
    let string = |text: &str| Event::String(text.to_owned());
    let events = [
        Event::Null,
        Event::Bool(true),
        Event::Bool(false),
        string("1"),
        string(""),
        Event::Key("1".to_owned()),
        Event::StartArray,
        Event::EndArray,
    ];
    for (index, left) in events.iter().enumerate() {
        for (other, right) in events.iter().enumerate() {
            assert_eq!(left.agrees_with(right), index == other, "{left:?} and {right:?}");
        }
        assert!(!Event::Number(Number::Float(1.0)).agrees_with(left) && !left.agrees_with(&Event::Number(Number::Text("1".to_owned()))));
    }
}

#[test]
fn depth_counts_what_is_open_at_once() {
    for (text, levels) in [("1", 0), ("[]", 1), (r#"{"a":[]}"#, 2), ("[[],[],[[]],[]]", 3), (r#"[{"a":{"b":1}},[2]]"#, 3)] {
        assert_eq!(depth(&events(text)), levels, "{text}");
    }
}

#[test]
fn any_number_looks_at_every_number_and_at_nothing_else() {
    let is_seven = |text: &str| text == "7";
    assert!(any_number(&events(r#"[1,{"a":[7]}]"#), is_seven));
    assert!(!any_number(&events(r#"["7",{"7":70}]"#), is_seven));
}

#[test]
fn a_key_repeats_only_within_its_object() {
    for text in [r#"{"a":1,"a":2}"#, r#"{"a":1,"b":{},"\u0061":2}"#, r#"[{"b":[{"a":1,"c":2,"a":3}]}]"#] {
        assert!(repeats_a_key(&events(text)), "{text}");
    }
    for text in [
        "1",
        r#"{"a":"a"}"#,
        r#"{"a":{"a":{"a":1}},"b":["b"]}"#,
        r#"[{"a":1},{"a":1}]"#,
        r#"{"a":{"b":1},"b":2}"#,
    ] {
        assert!(!repeats_a_key(&events(text)), "{text}");
    }
}
