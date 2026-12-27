# Security Policy

## Reporting a Vulnerability

Do not report security issues through public issues, pull requests or discussions.

Report them privately through GitHub, using [Report a vulnerability](https://github.com/mskvarc/jstrict/security/advisories/new).

The crate parses untrusted input, so this covers memory unsafety, and any input that makes a function panic, overflow the stack or loop without end. It also covers time or memory out of proportion to the input plus the output. Two costs are by design. Sorting, in `sort_keys` and canonical output, takes n log n, and indented output grows with the depth of the value.

The hash of the keys of a large object has no random seed on `wasm32-unknown-unknown` and on targets without an operating system, such as `thumbv7em-none-eabi`. Somebody who chooses the keys can slow down lookups there, up to a scan of the object for each. `ParseOptions` cannot rule that out, so limit the size of untrusted input on these targets.

Include the crate version, the enabled Cargo features, the target and any `RUSTFLAGS` (the kernels differ by target), a description of the issue and its impact, and steps or a minimal code sample that reproduce it.

Once a fix is published to crates.io, the advisory is made public and a [RustSec](https://rustsec.org) advisory is filed.
