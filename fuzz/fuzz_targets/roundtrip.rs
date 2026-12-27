//! What jstrict writes for a value reads as the same value, and is written in the same way again.
#![no_main]

use jstrict_oracles::{
    event::depth,
    layout::{INDENTED_DEPTH, Layout},
    subject::SUBJECT,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &[u8]| {
    let Some(value) = (SUBJECT.parser.read)(text) else { return };
    for layout in [Layout::Compact, Layout::Indented] {
        if layout == Layout::Indented && depth(&value.events) > INDENTED_DEPTH {
            continue;
        }
        let written = (SUBJECT.parser.write)(text, layout);
        let again = written.as_ref().and_then(|written| (SUBJECT.parser.read)(written.as_bytes()));
        assert_eq!(again.map(|again| again.events).as_ref(), Some(&value.events), "{layout:?}");
        assert_eq!(
            written.as_ref().and_then(|written| (SUBJECT.parser.write)(written.as_bytes(), layout)),
            written,
            "{layout:?}"
        );
    }
});
