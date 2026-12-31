# Contributing to jstrict

Thank you for helping improve `jstrict`. This guide explains how to report a problem, set up the project, and get a change merged.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md). To report a security issue, follow the [security policy](SECURITY.md) and do not open a public issue.

## Project Principles

Every review comes back to these, so read them before you write code.

- The crate implements published standards, chiefly RFC 8259, ECMA-404 and RFC 8785. A change to what parses, what is written or what is equal cites the section that justifies it.
- Every public item is a SemVer commitment, and [tests/frozen/](tests/frozen/) holds the behaviour that 1.x keeps.
- A new variant goes at the end of its enum. In the middle it changes the discriminants of those behind it, which `cargo semver-checks` reports as a breaking change.
- Nothing is lost without a word. An operation that can fail or lose information returns an `Option` or a `Result`, or its name and documentation say what is lost.
- No input makes any function panic or overflow the stack. Only the conversions through serde recurse, to at most 128 levels.
- Time and memory are linear in the input plus the output. The exceptions are sorting, in `sort_keys` and canonical output, which takes n log n, and indented output, whose length grows with the depth of the value.
- `unsafe_code` is denied, and `unsafe` appears only under a narrow `#[expect(unsafe_code, reason = "...")]`, with a `// SAFETY:` comment saying why the block is sound.
- The crate is `no_std` with `alloc`, and no build needs a C toolchain.
- Every vector kernel has a portable equivalent, which `--cfg jstrict_scalar` selects for a whole build, and is tested against it. On `x86_64` the crate picks its kernels at run time, and `--cfg 'jstrict_level="sse2"'` or `"avx2"` sets the highest level that it may pick. Rosetta on a Mac hides AVX2 from the tests unless `ROSETTA_ADVERTISE_AVX=1` is set.
- A value that was parsed lies in one block of memory, which counts its owners. A target without an instruction for that, such as `thumbv6m-none-eabi`, keeps no value in a block, and `--cfg jstrict_unshared` builds the crate like that for any target.

## Where the Code Is

A module is named after what it owns, and a module `value` is `src/value.rs` with its parts in `src/value/`. The `//!` at the top of each one says how its parts work together. A module uses only modules above it in this table, so the dependencies point one way.

| Module | Owns |
| --- | --- |
| `kind`, `span`, `location` | `Kind`, `Span` and `Location` |
| `message`, `pointer` | what the messages of errors have in common, and the steps of a JSON Pointer |
| `scan`, `memory`, `same_text`, `index`, `inline_text` | the vector kernels, allocations that can fail, the comparison of short texts, the hash index of a large object, and the storage of a short text |
| `number` | `Number`, `NumberBuf`, `NumberParts`, the grammar of a number and its conversions |
| `shape_error`, `raw_value` | `ShapeError` and `RawValue` |
| `value` | `Value`, `Array`, `Object` and `Str`, what changes them, and `From` for the types of Rust |
| `document` | `Document` and its table of nodes |
| `value_ref` | `ValueRef`, `View`, `ArrayRef`, `ObjectRef`, `Member`, and everything that reads: lookups, `read_required`, `walk` and `TryFrom` into the types of Rust |
| `parse` | the parser, `Reader`, `ParseOptions` and `ParseError` |
| `raw_view` | `RawView`, a look into a `RawValue` without a parse |
| `write` | the writer, `Format` and `quoted` |
| `merge_patch` | JSON Merge Patch |
| `compare` | `==`, `Hash` and `is_identical` |
| `canonical` | the canonical form and `CanonicalError` |
| `error`, `redacted` | `Error`, into which every other error turns, and the messages without anything from the JSON |
| `iter` | the public names of the iterators |
| `__private`, `json` | the macro `json!` and what it calls |
| `serde` | everything that goes through serde |

A method stands in the module that knows how to do the work, which need not be the one that owns the type. So `Value::parse` is in `parse`, `Value::to_string` in `write` and `Value::read_required` in `value_ref/read.rs`, and the storage knows neither the parser nor the writer. Some are easy to miss:

- `ShapeError::custom` is in `value_ref/conversion.rs`, because it takes a `ValueRef`.
- `TryFrom<&Number>` for the integers and floats of Rust is there too, because it fails with a `ShapeError`.
- `Location::path_in` is in `parse/path.rs`, because it reads the text again.
- `Object::duplicates` is in `value_ref/object.rs`, because it gives a `Member`.

Three words in the code have one meaning each. A location is a line and a column, a position is a number in a list or a text, counted from 0, and a `Place` is a pointer of the parser.

## Reporting a Bug

Open an issue with:

- the crate version and the Cargo features you enabled
- the target, and any `RUSTFLAGS`, since the kernels differ by target
- a minimal code sample that reproduces the problem
- what you expected and what happened
- if the crate disagrees with a standard, the section and the text that says so

If another library reads or writes JSON differently, check the standard first. The crate follows the standard, not other implementations.

## Proposing a Change

Open a pull request directly for a bug fix or a documentation fix.

Open an issue first for new functionality, a new public item, a new dependency or a breaking change, so the design is agreed before the code is written.

## Setting Up

The stable toolchain is pinned in `rust-toolchain.toml`, and `rustup` installs it on first use. Formatting, the docs.rs build of the docs, Miri and the fuzz targets run on the nightly that `fuzz/rust-toolchain.toml` pins, because `rustfmt.toml` uses unstable options and docs.rs builds with `--cfg docsrs`. The MSRV check needs Rust 1.89.0, the `rust-version` in `Cargo.toml`. The `no_std` check and the clippy runs for other targets need the targets below, and the other checks need the tools on the last line.

```sh
rustup toolchain install nightly-2026-09-25 --profile minimal --component rustfmt,miri,rust-src
rustup toolchain install 1.89.0 --profile minimal
rustup target add thumbv7em-none-eabi thumbv6m-none-eabi wasm32-unknown-unknown armv7-unknown-linux-gnueabihf
cargo install --locked taplo-cli cargo-deny cargo-machete cargo-hack cargo-semver-checks cargo-mutants cargo-fuzz cargo-nextest git-cliff@2.14.2
```

A newer nightly is a change of its own: it changes the channel of `fuzz/rust-toolchain.toml` and `NIGHTLY` in every workflow that names it.

## Before You Open a Pull Request

Each check below runs in CI and must pass with no warnings. The commands use the nightly of `fuzz/rust-toolchain.toml` as `nightly-2026-09-25`.

| Check | Command |
| --- | --- |
| Format | `cargo +nightly-2026-09-25 fmt --all --check`, and again with `--manifest-path fuzz/Cargo.toml` for the fuzz workspace |
| TOML format | `taplo fmt --check` |
| Clippy | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `cargo clippy --manifest-path fuzz/Cargo.toml --all-targets --locked -- -D warnings` for the fuzz workspace |
| Clippy per build | `cargo clippy --all-targets --locked -- -D warnings`; `cargo clippy --no-default-features --lib --tests --locked -- -D warnings`, and again with `--features serde`; `cargo clippy --all-features --lib --tests --locked -- -D warnings` under `RUSTFLAGS="--cfg jstrict_scalar"`; and `cargo clippy --all-features --lib --target <target> --locked -- -D warnings` for `wasm32-unknown-unknown` and `armv7-unknown-linux-gnueabihf`, and `cargo clippy --no-default-features --features serde --lib --target thumbv6m-none-eabi --locked -- -D warnings` |
| Tests | `cargo nextest run --workspace --all-features --locked` and `cargo test --workspace --all-features --doc --locked`, both once more under `RUSTFLAGS="--cfg jstrict_scalar"`, under `RUSTFLAGS="--cfg jstrict_unshared"`, and on `x86_64` under `RUSTFLAGS='--cfg jstrict_level="sse2"'`; `cargo nextest run --no-default-features --lib --locked`; `cargo nextest run --no-default-features --features serde --lib --locked`; `cargo test --package jstrict-serde-json --locked`, which builds `serde_json` with its default features; and `for example in examples/*.rs; do cargo run --all-features --locked --example "$(basename "$example" .rs)"; done`, because nextest only builds the examples |
| Test suites | `JSTRICT_CORPUS=<directory> cargo test --release --all-features --locked --test corpus --test differential`, after `JSTRICT_CORPUS=<directory> bash tests/corpus/fetch.sh` |
| Miri | `MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-symbolic-alignment-check" cargo +nightly-2026-09-25 miri nextest run --lib --all-features --target <target> --locked` for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `i686-unknown-linux-gnu` and `s390x-unknown-linux-gnu`, and again for `x86_64-unknown-linux-gnu` under `RUSTFLAGS="-C target-cpu=x86-64-v3"` with `scan::` at the end, which runs the AVX2 kernels. The other tests do not run in that build, because simdutf8 makes a pointer past the end of the text for a prefetch in its AVX2 code, and Miri stops there |
| Threads | `RUSTFLAGS="-Zsanitizer=thread" cargo +nightly-2026-09-25 test -Zbuild-std --target <target of this machine> --all-features --locked --lib --test threads --test value_ref thread` |
| `no_std` | `cargo build --no-default-features --target thumbv7em-none-eabi --locked`, and again with `--features serde`; `cargo build --no-default-features --features serde --target thumbv6m-none-eabi --locked` |
| MSRV | `cargo +1.89.0 check --lib --all-features --locked`, and again with `--no-default-features` in place of `--all-features`; and `cargo +1.89.0 test --package jstrict-serde-json --locked` |
| Feature powerset, without a C compiler | `CC=false CXX=false cargo hack check --feature-powerset --no-dev-deps` |
| Rustdoc | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --locked`, and again with `--no-default-features` in place of `--all-features` |
| Rustdoc as docs.rs builds it | `RUSTDOCFLAGS="-D warnings --cfg docsrs" cargo +nightly-2026-09-25 doc --no-deps --all-features --locked -Zunstable-options -Zrustdoc-scrape-examples` |
| SemVer | `cargo semver-checks check-release --all-features` |
| Frozen behaviour | `git diff <tag of the last release> -- tests/frozen/`, which may show lines that came in, and none that went or changed except imports, until the next major version; and `cargo test --all-features --locked --test frozen` after `git restore --source <tag of the last release> -- tests/frozen` |
| Licences, advisories, bans and sources | `cargo deny check`, and `cargo deny --manifest-path fuzz/Cargo.toml check` for the fuzz workspace |
| Unused dependencies | `cargo machete --with-metadata` |

CI also runs the tests on i686, on big-endian s390x, on AArch64, macOS and Windows, and each fuzz target for two minutes. Once a week it runs the mutation tests.

The lint levels in `Cargo.toml`, `fuzz/Cargo.toml`, `clippy.toml`, `rustfmt.toml`, `.taplo.toml` and `deny.toml` are project policy. Fix the code, not the lint. Do not lower a level or add `#[allow(...)]`. If you think a lint is wrong for one specific case, say why in the pull request.

## Tests

- Every module has tests, in a `tests` module next to it or in `tests/`.
- Every behaviour a standard defines is tested against that standard's own examples where it gives them, with the section cited.
- Every rejection the crate promises has a test that matches on the kind and the place of the error.
- Expected values come from a standard, a test suite or a calculation by hand, never from the output of the crate.
- The published test suites and the collections of JSON files are read by `tests/corpus/`. JSONTestSuite and the data of RFC 8785 are in `tests/data/`. The others take 740 MB, so `tests/corpus/fetch.sh` downloads them, and a test that does not find them says so and passes.
- `tests/oracles/` is a package of its own with a slow parser that follows the grammar of RFC 8259 rule by rule, with a reader of ABNF that holds this parser to the grammar as the standard prints it, and with other JSON parsers behind the same interface. A parser that differs from that grammar needs an entry in its list of departures, with the reason. `tests/oracles/Cargo.toml` is the only manifest that pins them, and a new version of one is a change to its list, to `tests/oracles/tests/` and to the comparison in the README.
- `tests/differential/` makes its texts in order: every short one, every sequence of tokens, every byte in every state of a parser, every small change to a few texts, every character and escape, and every place in a block of bytes. A release build goes further than a debug build. The slow parser also decides the path of each fault, so every text that is refused, here, in the corpus and under the fuzz targets, checks `path_in`.
- `tests/value/` makes the same random changes to an array or an object and to a plain list, and compares them after each. A change to them runs more sequences than the default 2,000: `PROPTEST_CASES=200000 cargo test --release --all-features --test value`.
- `tests/number/` turns random numbers into the types of Rust and back, and compares the text of floats with ryu-js. A change to the numbers runs more cases than the default 2,000: `PROPTEST_CASES=10000000 cargo test --release --all-features --test number`.
- `tests/write/` writes random values of every shape and compares a document with its copy. A change to the writer runs more than the default 500: `PROPTEST_CASES=1000000 cargo test --release --all-features --test write`.
- `tests/compare/` and `tests/canonical/` compare `==`, `Hash` and the canonical form with slow references, on random pairs of values that are close to each other, and the unit tests of `src/compare/` compare its walks with each other. A change to one of them runs more pairs than the default: `PROPTEST_CASES=1000000 cargo test --release --all-features --test compare --test canonical random::`, and for ten times as many pairs of the walks `PROPTEST_CASES=1000000 cargo test --release --all-features --lib compare::tests::random`.
- `tests/serde/` takes types there and back, through the formats of other crates too. `tests/serde-json/` is a package that compares jstrict with `serde_json`. A difference between the two needs a known reason there, and the reason a test. `PROPTEST_CASES` sets the number of its random cases as well.
- `tests/compile-fail/` has mistakes in `json!`, and beside each one the message that a user sees, which has to point at the wrong token. It also has uses of a reference after its document is gone, and code that must stay an error so that 1.x can grow. After a toolchain update has changed the messages, `TRYBUILD=overwrite cargo test --package jstrict-compile-fail` writes them again, and the difference is reviewed.
- The fuzz targets live in `fuzz/`, a cargo workspace of its own that builds on nightly: `cargo +nightly-2026-09-25 fuzz run <target> -- -dict=fuzz/json.dict`, for `parse`, `options`, `paths`, `reader`, `roundtrip`, `differential`, `jstrict_0_16`, `numbers`, `equality`, `edits`, `canonical` and `serde`. A change to the parser, the reader, the storage of a value, the path of a place, the writer, the numbers, `==`, the canonical form or what goes through serde runs the targets it reaches for a few minutes.
- `JSTRICT_CORPUS=<directory> bash tests/oracles/languages/compare-languages.sh` compares the grammar with the JSON parsers of node, Python, Go, Ruby and jq over the same files. It judges the slow parser. `bash tests/oracles/languages/compare-texts.sh` compares the canonical form with the one that node writes, and the path of a fault with the one that `encoding/json/jsontext` of Go gives, on generated texts and, with `JSTRICT_CORPUS`, on those files too.
- `cargo bench --package jstrict-benches` runs the benchmarks on generated documents, and with `JSTRICT_CORPUS` on those of the corpus too. The [published results](docs/benchmarks.md) come from a larger program that isn't in the repository. A change to a kernel or to the parser core also corrects the [design of the SIMD code](docs/simd.md) where it says something else.
- `python3 tests/mutants/run.py` makes about 5,000 small changes to the code, one at a time, and fails if no test notices one of them. It needs `rustup component add llvm-tools` and takes 15 to 30 minutes on a machine with 16 cores, and `--files 'index|rings'` looks at the files that match. `tests/mutants/unnoticed.txt` has the changes that no test can or has to notice, each under its reason. A new one gets a test, and a line there only if none is possible.
- A change meant to make something faster shows a benchmark before and after it.

## Dependencies

- Before writing new functionality, look for a well-maintained crate that already does it.
- Every downstream build pays for a dependency, so a new one needs a reason. When its default features pull in something the crate doesn't use, or `std`, set `default-features = false` and list only the features it needs.
- Declare full versions (`1.2.3`, never `1` or `1.2`) and no range operators. Keep every dependency table in alphabetical order.
- Enable optional dependencies with `dep:`.
- `Cargo.lock` and `fuzz/Cargo.lock` are committed, and CI builds with `--locked`.

## Commits

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org), written in lowercase. The types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `style`, `build`, `ci` and `chore`. Mark a breaking change with `!`, as in `feat(parse)!: count columns in bytes`.

The subject has at most 50 characters and says what changes. Most commits need no body. If the reason isn't obvious, the body gives it in a few lines of at most 72 characters. A commit that repairs another one is folded into it as long as neither is pushed.

The changelog is generated from commit messages with `git-cliff` 2.14.2, the version the release workflow uses, and a commit that does not follow the format is left out of it. Never edit `CHANGELOG.md` by hand. A release generates it before the tag is made, with the version and the message the tag will have.

```sh
git cliff --tag v1.2.3 --with-tag-message "The message of the tag" -o CHANGELOG.md
```

## Pull Requests

- Keep a pull request to one concern.
- A change to an API updates every caller in the same pull request, and nothing is kept around for compatibility.

## Licence

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed under the [Apache License, Version 2.0](LICENSE-APACHE.md) and the [MIT licence](LICENSE-MIT.md), without any additional terms or conditions.
