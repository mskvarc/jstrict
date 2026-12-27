//! jstrict 0.16 differs from the grammar of RFC 8259 only in its known faults, so it can stand beside a later version.
#![no_main]

use jstrict_oracles::{parsers::jstrict_0_16, reference};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &[u8]| {
    assert_eq!(jstrict_0_16::PARSER.unexplained(text, &reference::read(text)), []);
});
