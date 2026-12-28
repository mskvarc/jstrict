//! Values that share memory do what nested lists do, whatever is changed, copied, moved and dropped, and in whatever order.
#![no_main]

use jstrict_oracles::edits::run;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let mut bytes = input.iter().copied();
    run(input.len().div_ceil(8), |bound| usize::from(bytes.next().unwrap_or_default()) % bound);
});
