//! What must not outlive a text or a value, and what must not change while somebody reads it.
//!
//! A lifetime that is too long compiles in every correct program, so no other test would notice one.

#[test]
fn a_reference_ends_before_what_it_is_from() {
    trybuild::TestCases::new().compile_fail("borrows/*.rs");
}
