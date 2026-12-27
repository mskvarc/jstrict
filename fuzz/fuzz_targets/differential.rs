//! The parsers of other crates agree on what a text says, apart from their known limits.
#![no_main]

use jstrict_oracles::{
    parsers::{serde_json, simd_json, sonic_rs},
    reference,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &[u8]| {
    let expected = reference::read(text);
    for parser in [serde_json::PARSER, simd_json::PARSER, sonic_rs::PARSER] {
        assert_eq!(parser.unexplained(text, &expected), [], "{}", parser.name);
    }
});
