//! Mistakes in `json!`, and what the compiler says about each. Each message has to point at the token that is wrong.
//!
//! A new compiler can word its messages in another way. `TRYBUILD=overwrite cargo test --package jstrict-compile-fail` writes
//! them again, and the difference shows whether they still help.

#[test]
fn a_mistake_in_a_literal_is_shown_where_it_is() {
    trybuild::TestCases::new().compile_fail("json/*.rs");
}
