//! Code that would compile only if the crate lost a freedom that it keeps for later versions, or a check that it promises.

#[test]
fn what_is_not_promised_does_not_compile() {
    trybuild::TestCases::new().compile_fail("promises/*.rs");
}
