//! What a value that is built holds: the room that was asked for, and no more than its parts need.

use std::mem::size_of;

use jstrict::{Array, Object, RawValue, Str, Value};

use crate::allocator::{Then, held, most_held, spare_blocks_like_the_last, with_blocks_of, with_only};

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

/// The most bytes that a text or a number keeps in place, which are 24 bytes on a target with 64 bits.
const IN_PLACE: usize = size_of::<Str>();

/// The most bytes that the block of a parsed value takes besides what is in it.
const BLOCK: usize = 128;

/// A longer one takes its length and no more, and a block if it was parsed.
#[test]
fn a_short_text_takes_no_memory_of_its_own() {
    for length in 0..=IN_PLACE + 2 {
        let expected = if length <= IN_PLACE { 0 } else { length };
        let text = "a".repeat(length);
        let (string, bytes) = kept(|| Str::from(&*text));
        assert_eq!((string.as_str(), bytes), (&*text, expected), "{length}");
        let (value, bytes) = kept(|| Value::parse(format!("\"{text}\"")).unwrap());
        assert_eq!(value.as_str(), Some(&*text));
        assert!(
            (expected..=expected * (BLOCK + 1)).contains(&bytes) && bytes <= expected + BLOCK,
            "{bytes} for {length}"
        );
        let number = "1".repeat(length + 1);
        let (_, bytes) = kept(|| Value::parse(&number).unwrap());
        assert!(
            if length < IN_PLACE {
                bytes == 0
            } else {
                bytes > length && bytes <= length + BLOCK
            },
            "{bytes} for {length}"
        );
    }
}

/// The room for a value that is parsed is a guess, which is right for a text that is the same everywhere.
#[test]
fn a_parsed_value_has_little_room_to_spare() {
    let member = size_of::<Value>() + size_of::<Str>();
    let long = "a".repeat(1_000);
    for count in [1, 10, 1_000, 100_000] {
        for (part, size) in [
            ("[0,0]".to_owned(), 3 * size_of::<Value>()),
            (r#"{"a":0}"#.to_owned(), size_of::<Value>() + member),
            ("[[[[]]]]".to_owned(), 4 * size_of::<Value>()),
            (format!("\"{long}\""), size_of::<Value>() + long.len()),
        ] {
            let text = format!("[{}{part}]", (part.clone() + ",").repeat(count - 1));
            if text.len() > 10_000_000 {
                continue;
            }
            let (value, bytes) = kept(|| Value::parse(&text).unwrap());
            assert_eq!(value.as_array().map(|array| array.len()), Some(count));
            // Each list has 8 bytes in front of it, and a block starts with four times the length of a small text.
            let needed = count * (size + 32) + 32;
            let most = (needed + needed / 4).max(4 * text.len().min(4_000)) + 17_000.min(needed);
            assert!(bytes <= most + BLOCK, "{bytes} for {count} times {part:.20}, which needs {needed}");
        }
    }
}

/// Such a list moves whenever its memory is full, and at the end what is behind it goes back.
#[test]
fn a_list_of_short_parts_has_no_room_to_spare() {
    for count in [100, 700, 3_000, 40_000] {
        for (part, size) in [("0", size_of::<Value>()), (r#""a":0"#, size_of::<Value>() + size_of::<Str>())] {
            let parts = Vec::from_iter((0..count).map(|_| part)).join(",");
            let (open, close) = if part == "0" { ('[', ']') } else { ('{', '}') };
            for text in [format!("{open}{parts}{close}"), format!("[[{open}{parts}{close}],null]")] {
                let (_, bytes) = kept(|| Value::parse(&text).unwrap());
                let needed = count * size;
                assert!(bytes <= needed + needed / 8 + 600, "{bytes} for {needed} in {text:.12}");
            }
        }
    }
}

/// When such lists end, only the brackets of those around them are left of the text, but their parts are still to come.
#[test]
fn lists_that_end_together_share_their_blocks() {
    let levels = 1_000;
    // Where a block can't count its owners, each list and each long text has one of its own in the end.
    let most = if cfg!(jstrict_unshared) { 110_000 } else { 100 };
    // The block of an error is spared, as this is the last one.
    assert!(Value::parse("").is_err());
    spare_blocks_like_the_last();
    for part in ["0,", r#""a text that is not short","#] {
        let text = format!("{}[]{}", format!("[{}", part.repeat(100)).repeat(levels), "]".repeat(levels));
        let (value, _) = with_only(most, Then::StaysOut, || Value::parse(&text));
        assert_eq!(value.unwrap().as_array().unwrap().len(), 101, "{part}");
    }
}

/// A list asks for twice its memory when it has to move, and for less if there isn't that much.
#[test]
fn a_list_grows_as_long_as_there_is_memory_for_it() {
    for count in (10_000..20_000).step_by(700) {
        let text = format!("[{}0{}]", "0,".repeat(count - 1), " ".repeat(8 * count));
        let needed = count * size_of::<Value>();
        let value = with_blocks_of(needed + needed / 7, || Value::parse(&text));
        assert_eq!(value.unwrap().as_array().unwrap().len(), count);
    }
}

/// A part that is small against the rest gets memory of its own when it is taken out or copied.
#[test]
fn a_small_part_of_a_large_value_keeps_little_memory() {
    let part = r#"{"name":"a string that a value does not keep in place","list":[1,[2,3]]}"#;
    let text = format!("[{}{part}]", (part.to_owned() + ",").repeat(9_999));
    let parse = || Array::try_from(Value::parse(&text).unwrap()).unwrap();
    let ways: [fn(Array) -> Value; 6] = [
        |mut array| array[7].take(),
        |mut array| array.remove(7),
        |mut array| array.pop().unwrap(),
        |mut array| array.swap_remove(7),
        |array| array[7].clone(),
        |array| array.into_iter().nth(7).unwrap(),
    ];
    for (number, way) in ways.into_iter().enumerate() {
        let (value, bytes) = kept(|| way(parse()));
        assert_eq!(value.to_string(), part);
        assert!(bytes < 1_000, "{bytes} for way {number}");
    }
    // The same for a member of an object, and for its key.
    let text = format!(r#"{{"part":{part},"a key that an object does not keep in place":{text}}}"#);
    let (values, bytes) = kept(|| {
        let mut object = Object::try_from(Value::parse(&text).unwrap()).unwrap();
        let removed = object.remove_all("part").unwrap();
        let (key, _) = object.into_iter().next().unwrap();
        (removed, key)
    });
    assert_eq!(
        (values.0.to_string(), &*values.1),
        (part.to_owned(), "a key that an object does not keep in place")
    );
    assert!(bytes < 1_000, "{bytes}");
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
