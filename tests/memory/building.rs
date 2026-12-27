//! What a value that is built holds: the room that was asked for, and no more than its parts need.

use std::mem::size_of;

use jstrict::{Array, Object, RawValue, Str, Value};

use crate::allocator::{held, most_held};

/// The bytes that `build` leaves with its answer.
fn kept<T>(build: impl FnOnce() -> T) -> (T, usize) {
    let before = held();
    let answer = build();
    (answer, held() - before)
}

#[test]
fn a_container_with_enough_room_asks_for_no_more() {
    let mut with_capacity = Array::with_capacity(100);
    let mut reserved = Array::from([0]);
    reserved.reserve(100);
    let mut object = Object::with_capacity(40);
    let keys: Vec<Str> = (0..40).map(|number| Str::from(number.to_string())).collect();
    let ((), most) = most_held(|| {
        with_capacity.extend(0..100);
        reserved.extend(0..100);
        for key in keys {
            object.push(key, 1);
        }
    });
    assert_eq!((most, with_capacity.len(), reserved.len(), object.len()), (0, 100, 101, 40));
}

/// The most bytes that a text or a number keeps in place: three words, which are 24 bytes on a target with 64 bits.
const IN_PLACE: usize = 3 * size_of::<usize>();

/// A longer one takes its length and no more.
#[test]
fn a_short_text_takes_no_memory_of_its_own() {
    for length in 0..=IN_PLACE + 2 {
        let expected = if length <= IN_PLACE { 0 } else { length };
        let text = "a".repeat(length);
        let (string, bytes) = kept(|| Str::from(&*text));
        assert_eq!((string.as_str(), bytes), (&*text, expected), "{length}");
        let (value, bytes) = kept(|| Value::parse(format!("\"{text}\"")).unwrap());
        assert_eq!((value.as_str(), bytes), (Some(&*text), expected), "{length}");
        let number = "1".repeat(length + 1);
        let (_, bytes) = kept(|| Value::parse(&number).unwrap());
        assert_eq!(bytes, if length < IN_PLACE { 0 } else { length + 1 }, "{length}");
    }
}

/// Every list of a value that was parsed is as long as it has to be.
#[test]
fn a_parsed_value_has_no_room_to_spare() {
    for count in [1, 10, 1_000] {
        let arrays = format!("[{}[0,0]]", "[0,0],".repeat(count - 1));
        let (value, bytes) = kept(|| Value::parse(&arrays).unwrap());
        assert_eq!(value.as_array().map(|array| array.len()), Some(count));
        assert_eq!(bytes, 3 * count * size_of::<Value>(), "{count} arrays");
        let objects = format!("[{}{{\"a\":0}}]", "{\"a\":0},".repeat(count - 1));
        let (value, bytes) = kept(|| Value::parse(&objects).unwrap());
        assert_eq!(value.as_array().map(|array| array.len()), Some(count));
        assert!(bytes <= count * (2 * size_of::<Value>() + size_of::<Str>() + 64), "{bytes} for {count} objects");
    }
}

/// A text that is only checked needs one copy of itself. A decoded string or key is gone as soon as it has been looked at.
#[test]
fn a_check_keeps_no_string_that_it_has_decoded() {
    let strings = format!("[{}0]", "\"\\n\",".repeat(10_000));
    let keys = format!("{{{}\"\":0}}", "\"\\n\":0,".repeat(10_000));
    for text in [strings, keys] {
        let (is_json, most) = most_held(|| RawValue::parse(&text).is_ok());
        assert!(is_json && most < text.len() + 1_000, "{most} bytes for a text of {}", text.len());
    }
}

/// serde tells how many parts there are, so the list gets its size at once.
#[cfg(feature = "serde")]
#[test]
fn a_list_that_goes_through_serde_gets_its_room_at_once() {
    let numbers = vec![7_u32; 1_000];
    let (value, most) = most_held(|| jstrict::to_value(&numbers).unwrap());
    assert!(most <= 1_000 * size_of::<Value>() + 64, "{most}");
    let (list, most) = most_held(|| jstrict::from_value::<Vec<u32>>(&value).unwrap());
    assert_eq!(list, numbers);
    assert!(most <= 1_000 * size_of::<u32>() + 64, "{most}");
}

/// A string with escapes makes its text longer, by no more than six bytes for each of its own.
#[cfg(feature = "serde")]
#[test]
fn a_string_with_escapes_gets_no_more_room_than_it_can_need() {
    for text in [format!("{}\n", "a".repeat(100_000)), "\n".repeat(100_000), format!("\n{}", "a".repeat(100_000))] {
        let (json, most) = most_held(|| jstrict::to_string(&text).unwrap());
        assert!(json.len() > text.len() && most < 6 * text.len(), "{most} bytes for a string of {}", text.len());
    }
}
