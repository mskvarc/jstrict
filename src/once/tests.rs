//! One value for all threads, and every block freed once. Miri sees a block that leaks or is freed twice.

use crate::{memory::NoMemory, once::Once};
use alloc::{format, string::String, sync::Arc, vec::Vec};
use core::ptr;
use std::thread;

#[test]
fn a_value_is_made_once_and_stays_where_it_is() {
    let once = Once::new();
    assert_eq!(once.get(), None);
    let first: *const String = once.get_or_make(|| Ok(String::from("a"))).unwrap();
    let second = once.get_or_make(|| panic!("it was made already")).unwrap();
    assert!(ptr::eq(first, second) && ptr::eq(first, once.get().unwrap()));
    assert_eq!(second, "a");
}

#[test]
fn a_value_that_finds_no_memory_can_be_made_later() {
    let once = Once::new();
    assert_eq!(once.get_or_make(|| Err(NoMemory)), Err(NoMemory));
    assert_eq!(once.get(), None);
    assert_eq!(once.get_or_make(|| Ok(1)), Ok(&1));
}

/// The one inside of `make` is done first, so the one around it has to drop its own.
#[test]
fn whoever_is_done_first_decides() {
    let (once, dropped) = (Once::new(), Arc::new(()));
    let outer = once.get_or_make(|| {
        let inner = once.get_or_make(|| Ok((1, Arc::clone(&dropped))));
        assert_eq!(inner.map(|(number, _)| *number), Ok(1));
        Ok((2, Arc::clone(&dropped)))
    });
    assert_eq!(outer.map(|(number, _)| *number), Ok(1));
    assert_eq!(Arc::strong_count(&dropped), 2);
    drop(once);
    assert_eq!(Arc::strong_count(&dropped), 1);
}

#[test]
fn threads_that_make_it_at_the_same_time_see_the_same_value() {
    let count = if cfg!(miri) { 3 } else { 100 };
    for round in 0..count {
        let once = Once::new();
        let found: Vec<(usize, String)> = thread::scope(|scope| {
            let threads: Vec<_> = (0..4)
                .map(|number| {
                    let once = &once;
                    scope.spawn(move || {
                        let value = once.get_or_make(|| Ok(format!("{round} by {number}"))).unwrap();
                        (ptr::from_ref(value).addr(), value.clone())
                    })
                })
                .collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        assert!(found.windows(2).all(|two| two[0] == two[1]), "{found:?}");
    }
}
