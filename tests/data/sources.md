# Sources of the test data

The files here are data and are never run. Each directory from another project holds unchanged copies from one commit, and the licence of that project.

## json-test-suite

`test_parsing`, `test_transform` and `LICENSE` of https://github.com/nst/JSONTestSuite at commit 1ef36fa01286573e846ac449e8683f8833c5b26a. Licence: MIT.

## rfc-8785

`testdata/input`, `testdata/output`, `testdata/outhex`, `testdata/README.md` and `LICENSE` of https://github.com/cyberphone/json-canonicalization at commit 32a48195b9b20fe67b1795e39e4509f14d860b45. Licence: Apache-2.0.

## abnf

The grammars of RFC 8259 (sections 2 to 7), RFC 6901 (section 3) and RFC 3629 (section 4), and the two rules of RFC 5234 (appendix B.1) that they use, copied from https://www.rfc-editor.org/rfc/ without the prose between the rules. Licence: the BSD licence that the IETF Trust gives for code in an RFC.

## golden

Written by hand for this crate. `tests/write/golden.rs` explains the names.
