//! Values that share a block, under Miri too, which runs the tests of the crate and not those beside it.

#[cfg(not(jstrict_unshared))]
mod sharing;

use crate::value::{Array, Value};
use alloc::{format, string::String, vec::Vec};
use core::mem;
use jstrict_oracles::{edits::run, pairs::Random};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Barrier,
    thread,
};

/// A text with a string and a container of each kind on two levels, `count` times.
fn text(count: usize) -> String {
    let long = "a string that a value does not keep in place";
    let part = format!(r#"{{"id":1,"{long}":"{long}","list":[[1,2],"{long}",{{"a":null}}]}}"#);
    format!("[{}]", Vec::from_iter((0..count).map(|_| part.as_str())).join(","))
}

/// The items of a value that is an array.
fn items(value: &mut Value) -> &mut Array {
    value.as_array_mut().unwrap()
}

#[test]
fn values_that_share_memory_change_and_go_in_any_order() {
    let (seeds, steps) = if cfg!(miri) { (3, 40) } else { (100, 200) };
    for seed in 0..seeds {
        let mut random = Random::new(1_000 + seed);
        run(steps, |bound| random.below(bound));
    }
}

#[test]
fn threads_change_and_drop_values_of_one_block() {
    let threads = 3;
    let mut whole = Value::parse(text(threads)).unwrap();
    let expected = whole.to_string();
    // Copies of everything, and the parts themselves, all of one block.
    let copies: Vec<Value> = (0..threads).map(|_| whole.clone()).collect();
    let parts: Vec<Value> = items(&mut whole).iter_mut().map(mem::take).collect();
    drop(whole);
    let start = Barrier::new(threads);
    thread::scope(|scope| {
        for (mut copy, mut part) in copies.into_iter().zip(parts) {
            let (start, expected) = (&start, &expected);
            scope.spawn(move || {
                start.wait();
                let again = copy.clone();
                items(&mut copy)[1] = part.as_object_mut().unwrap().get_last_mut("list").unwrap().take();
                items(&mut items(&mut copy)[1])[0] = Value::Null;
                assert_eq!(again.to_string(), *expected);
                assert!(copy != again && !part.is_null());
            });
        }
    });
}

/// A program can leak a value, and with it an owner of the block. That's no reason to touch the block again.
#[test]
fn a_value_that_is_forgotten_only_leaks() {
    let value = Value::parse(text(1)).unwrap();
    let mut copy = value.clone();
    #[cfg(not(miri))]
    mem::forget(value);
    items(&mut copy).clear();
    assert!(items(&mut copy).is_empty());
}

/// What a caller gives to `extend`, `retain` and the like can panic, and then the list has to be there with what it had.
#[test]
fn a_panic_in_the_middle_of_a_change_leaves_a_whole_value() {
    let changes: [fn(&mut Value); 5] = [
        |value| items(value).extend((0..5).map(|number| if number == 3 { panic!("a test") } else { number })),
        |value| {
            let mut left = 2;
            items(value).retain(|_| {
                left -= 1;
                assert!(left > 0, "a test");
                false
            });
        },
        |value| {
            let object = items(value)[0].as_object_mut().unwrap();
            object.retain(|key, _| {
                assert_ne!(key, "list", "a test");
                false
            });
        },
        |value| {
            let object = items(value)[0].as_object_mut().unwrap();
            object.get_last_or_insert_with("new", || -> Value { panic!("a test") });
        },
        |value| items(value).sort_by(|_, _| panic!("a test")),
    ];
    for change in changes {
        for is_shared in [false, true] {
            let mut value = Value::parse(text(3)).unwrap();
            let copy = is_shared.then(|| value.clone());
            let result = catch_unwind(AssertUnwindSafe(|| change(&mut value)));
            assert!(result.is_err());
            // Everything that is left is a whole value, and can be changed and dropped.
            let again = Value::parse(value.to_string()).unwrap();
            assert_eq!(value, again);
            items(&mut value).push(1);
            assert!(copy.is_none_or(|copy| copy.to_string() == text(3)));
        }
    }
}

/// The parts of a list own what is in them as soon as somebody can take them, and nothing is dropped twice.
#[test]
fn an_iterator_that_stops_early_drops_the_rest() {
    for taken in 0..4 {
        for is_shared in [false, true] {
            let value = Value::parse(text(3)).unwrap();
            let copy = is_shared.then(|| value.clone());
            let mut items = Array::try_from(value).unwrap().into_iter();
            let parts: Vec<Value> = items.by_ref().take(taken).collect();
            let last = items.next_back();
            let rest = items.clone();
            drop(items);
            assert_eq!((parts.len(), rest.len()), (taken.min(3), 2_usize.saturating_sub(taken)));
            assert_eq!(last.is_some(), taken < 3);
            drop(copy);
            assert!(
                parts
                    .iter()
                    .chain(&last)
                    .chain(&rest.collect::<Vec<_>>())
                    .all(|part| part.as_object().unwrap().len() == 3)
            );
        }
    }
}
