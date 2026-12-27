//! Finding members in objects that have an index. The unit tests of `document::lookup` count how many keys that reads.

use jstrict::{Document, Location, ShapeErrorKind, Value, ValueRef};

/// More members than any object without an index has.
const MANY: usize = 10_000;

/// The text of an object with `MANY` members, whose keys `key` gives by their numbers.
fn object(key: impl Fn(usize) -> String) -> String {
    let members: Vec<_> = (0..MANY).map(|number| format!("{:?}:{number}", key(number))).collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn every_key_of_a_large_object_is_found() {
    let text = object(|number| format!("key {number}"));
    let document = Document::parse(&text).unwrap();
    let value = Value::parse(&text).unwrap();
    for root in [document.root(), ValueRef::from(&value)] {
        let object = root.as_object().unwrap();
        for number in 0..MANY {
            let found = object.get_required(&format!("key {number}")).unwrap();
            assert_eq!(found.as_number().unwrap().as_str(), number.to_string());
        }
        assert!(object.get_last("key").is_none());
        assert_eq!(object.duplicates().count(), 0);
    }
}

/// The first two members with the key are the ones that a reader has to compare.
#[test]
fn an_error_about_a_duplicate_key_has_the_locations_of_the_first_two() {
    for between in [0, 1_000] {
        let others = (0..between).map(|number| format!("\"{number}\": 0,\n")).collect::<Vec<_>>().concat();
        let text = format!("{{\"id\": 1,\n{others}\"id\": 2, \"id\": 3}}");
        let document = Document::parse(&text).unwrap();
        let error = document.root().get_optional("id").unwrap_err();
        let line_and_column = |location: Option<Location>| location.map(|at| (at.line(), at.column()));
        assert_eq!((error.kind(), error.key()), (ShapeErrorKind::DuplicateKey, Some("id")));
        assert_eq!(
            (line_and_column(error.first_key_location()), line_and_column(error.location())),
            (Some((1, 2)), Some((between + 2, 1)))
        );
    }
}

#[test]
fn many_equal_keys_are_read_one_after_the_other() {
    let text = object(|_| String::from("a"));
    let document = Document::parse(&text).unwrap();
    let object = document.root().as_object().unwrap();
    let numbers = object.get_all("a").map(|value| value.as_number().unwrap().as_str().to_owned());
    assert!(numbers.eq((0..MANY).map(|number| number.to_string())));
    assert_eq!(object.duplicates().count(), MANY - 1);
    assert_eq!(object.get_last("a").unwrap().source(), Some("9999"));
}
