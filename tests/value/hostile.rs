//! What input that somebody chose to be bad costs, and what a panic of the caller leaves behind.

use std::panic::{AssertUnwindSafe, catch_unwind};

use jstrict::{Number, Object, Value};

/// How often the bad objects have their key. A step that walks past all of them for each would take minutes here.
const MANY: usize = 100_000;

/// An object with `MANY` members that all have the key `a`.
fn equal_keys() -> Object {
    (0..MANY).map(|number| ("a", number)).collect()
}

/// The text of a number.
fn digits(value: Option<&Value>) -> Option<&str> {
    value?.as_number().map(Number::as_str)
}

#[test]
fn many_equal_keys_are_built_read_and_taken_out() {
    let mut object = Object::new();
    for number in 0..MANY {
        object.push("a", number);
        assert_eq!(object.contains_key("a"), object.get_last("a").is_some());
    }
    assert_eq!(object.get_all("a").count(), MANY);
    assert_eq!(object.duplicates().count(), MANY - 1);
    assert_eq!(digits(object.insert("a", true).as_ref()), Some("99999"));
    assert_eq!(object.len(), 1);

    let mut object = equal_keys();
    assert_eq!(digits(object.remove_all("a").as_ref()), Some("99999"));
    assert!(object.is_empty());

    let mut object = equal_keys();
    object.push("b", 0);
    assert_eq!(object.rename_key("a", "b"), MANY);
    assert_eq!(object.get_all("b").count(), MANY + 1);
    object.sort_keys();
    object.retain(|key, _| key == "b");
    assert_eq!(digits(object.clone().get_last("b")), Some("0"));
}

#[test]
fn many_different_keys_are_set_and_read() {
    let mut object = Object::new();
    for number in 0..MANY {
        assert!(object.insert(number.to_string(), number).is_none());
    }
    for number in 0..MANY {
        assert!(object.insert(number.to_string(), number + 1).is_some());
        assert_eq!(object.rename_key(&number.to_string(), format!("key {number}")), 1);
    }
    assert_eq!(object.duplicates().count(), 0);
    assert_eq!(digits(object.get_last("key 7")), Some("8"));
    assert_eq!(object.len(), MANY);
}

#[test]
fn a_panic_in_a_function_of_the_caller_leaves_right_lookups() {
    let mut object: Object = (0..100).map(|number| (number.to_string(), number)).collect();
    let retained = catch_unwind(AssertUnwindSafe(|| {
        object.retain(|key, _| {
            assert_ne!(key, "20", "a mistake of the caller");
            key != "3"
        });
    }));
    assert!(retained.is_err());
    assert_eq!((object.len(), object.contains_key("3"), digits(object.get_last("30"))), (99, false, Some("30")));
    object.push("30", 100);
    assert_eq!((object.get_all("30").count(), digits(object.get_last("99"))), (2, Some("99")));
}

#[test]
fn a_member_past_the_end_panics_and_changes_nothing() {
    let mut object: Object = (0..100).map(|number| (number.to_string(), number)).collect();
    assert!(catch_unwind(AssertUnwindSafe(|| object.insert_at(101, "new", 0))).is_err());
    assert_eq!(
        (object.len(), object.contains_key("new"), digits(object.get_last("99"))),
        (100, false, Some("99"))
    );
    // Another key takes the place at which the refused member would be.
    object.push("other", 100);
    object.push("last", 101);
    assert_eq!((digits(object.get_last("other")), digits(object.get_last("last"))), (Some("100"), Some("101")));
    assert!(!object.contains_key("new"));
}
