//! Several threads that make the value at the same time.

use crate::once::Once;
use alloc::{format, string::String, vec::Vec};
use core::ptr;
use std::thread;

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
