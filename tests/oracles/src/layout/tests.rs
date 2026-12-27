//! Both texts of small values, by hand.

use super::{Layout, write};
use crate::{event::Event, reference::read};

/// The events of a text.
fn events(text: &str) -> Vec<Event> {
    read(text.as_bytes()).unwrap().events
}

#[test]
fn a_nested_value_has_a_line_for_each_item() {
    let events = events(r#"{"a":[1,{"b":[]},{}],"c":"d"}"#);
    let compact = r#"{"a":[1,{"b":[]},{}],"c":"d"}"#;
    let indented = r#"{
  "a": [
    1,
    {
      "b": []
    },
    {}
  ],
  "c": "d"
}"#;
    assert_eq!(write(&events, Layout::Compact).unwrap(), compact);
    assert_eq!(write(&events, Layout::Indented).unwrap(), indented);
}

/// RFC 8785 section 3.2.2.2.
#[test]
fn only_what_has_to_be_escaped_is_escaped() {
    let events = [Event::String("\u{8}\t\n\u{c}\r\"\\/\u{1f}\u{7f}\u{2028}\u{1d11e}".to_owned())];
    assert_eq!(
        write(&events, Layout::Compact).unwrap(),
        "\"\\b\\t\\n\\f\\r\\\"\\\\/\\u001f\u{7f}\u{2028}\u{1d11e}\""
    );
}
