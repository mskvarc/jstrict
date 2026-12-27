<h1 align="center">jstrict</h1>

<p align="center">
  <strong>Strict JSON for Rust that keeps member order, duplicate keys and every digit.</strong><br>
  Parse, edit, compare and write RFC 8259 JSON. It's <code>no_std</code>, no input makes it panic, and parsing uses SIMD on AArch64 and x86-64.
</p>

<p align="center">
  <a href="#overview">Overview</a> ·
  <a href="#usage">Usage</a> ·
  <a href="#features">Features</a> ·
  <a href="#correctness">Correctness</a> ·
  <a href="#scope">Scope</a> ·
  <a href="#comparison">Comparison</a> ·
  <a href="#stability">Stability</a> ·
  <a href="#licence">Licence</a>
</p>

<p align="center">
  <a href="https://crates.io/crates/jstrict"><img alt="crates.io" src="https://img.shields.io/crates/v/jstrict"></a>
  <a href="https://docs.rs/jstrict"><img alt="docs.rs" src="https://img.shields.io/docsrs/jstrict"></a>
  <a href="#licence"><img alt="licence: MIT OR Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue"></a>
  <img alt="msrv: 1.89.0" src="https://img.shields.io/badge/msrv-1.89.0-orange">
</p>

<p align="center">
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/tests.yaml"><img alt="tests" src="https://github.com/mskvarc/jstrict/actions/workflows/tests.yaml/badge.svg"></a>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/clippy.yaml"><img alt="clippy" src="https://github.com/mskvarc/jstrict/actions/workflows/clippy.yaml/badge.svg"></a>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/miri.yaml"><img alt="miri" src="https://github.com/mskvarc/jstrict/actions/workflows/miri.yaml/badge.svg"></a>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/deny.yaml"><img alt="deny" src="https://github.com/mskvarc/jstrict/actions/workflows/deny.yaml/badge.svg"></a>
</p>

---

## Overview

Most JSON parsers drop things without telling you. Read `{"to": "a", "amount": 0.10, "to": "b"}` into a map of floats, write it back out, and you've lost one of the two `to` members and a digit of the amount. Plenty of programs never notice. You will if you pass JSON along, edit it, compare it or sign it, or if you have to tell someone where their file is broken. That's what `jstrict` is for.

- It accepts the grammar of [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) and nothing else. Comments, trailing commas, `NaN`, a byte order mark and invalid UTF-8 are all errors. There's no lenient mode, because two programs that each repair a broken text can end up reading different things from it.
- `Document` is a parsed text. It's read-only, and it knows the line and column of every value. `Value` is the one you can change. Write your reading code once, against `ValueRef`, and it works on both.
- It doesn't lose data behind your back. A `Number` keeps all its digits and is only rounded when you ask for an `f64` or `f32` by name. `to_f64` gives you a float only if no digit is lost. Lookups say in their name what they do with a duplicate key.
- `==` follows [RFC 6902 section 4.6](https://www.rfc-editor.org/rfc/rfc6902#section-4.6) and JSON Schema, so `1.0` equals `1` and member order doesn't matter. When it does matter, `is_identical` also compares the order of members and the spelling of numbers.
- Errors tell you what's wrong, what was expected, and the line and column. They don't show the contents of strings, because errors end up in logs. The one exception is the name of an enum variant that your type doesn't have.
- `canonical` writes the [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) form, for signatures and hashes.
- With the `serde` feature you can read and write your own types, and a `NumberBuf` or `Value` field keeps every digit in both directions.

## Usage

```sh
cargo add jstrict
```

### Which type to use

| Type | Use it for |
|---|---|
| `Document` | Reading a text. It's read-only, and its errors have a line and column |
| `Value` | Changing JSON, or building it with `json!` or from Rust types |
| `ValueRef` | Functions that read either of the two, like `fn total<'a>(cart: impl Into<ValueRef<'a>>)` |
| `RawValue` | JSON that you check once and pass on exactly as written |
| Your own types | `from_str`, `from_value`, `to_string` and `to_writer`, with the `serde` feature |

### Reading a text

Use `ParseOptions` to say what you won't accept from outside. Then read each member with `?`, straight into the type you want. An integer that doesn't fit is an error and never gets truncated. Lists go into a `Vec`.

```rust
use jstrict::{Error, ParseOptions};

const REQUEST: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64).max_values(10_000);

struct Order {
    id: String,
    quantity: u32,
    tags: Vec<String>,
    note: Option<String>,
}

fn read_order(body: &[u8]) -> Result<Order, Error> {
    let order = REQUEST.parse_document(body)?;
    Ok(Order {
        id: order.read_required("id")?,
        quantity: order.read_required("quantity")?,
        tags: order.read_required("tags")?,
        note: order.read_optional("note")?,
    })
}

fn main() -> Result<(), Error> {
    let order = read_order(br#"{"id": "a7", "quantity": 2, "tags": ["new"], "note": null}"#)?;
    assert_eq!((order.id.as_str(), order.quantity, order.note), ("a7", 2, None));
    assert_eq!(order.tags, ["new"]);

    let error = read_order(br#"{"id": "a7"}"#).map(|order| order.id).unwrap_err();
    assert_eq!(error.to_string(), r#"missing key "quantity" in the object at line 1, column 1"#);

    let error = read_order(br#"{"id": "a7", "quantity": 2, "id": "a8"}"#).map(|order| order.id).unwrap_err();
    assert_eq!(error.to_string(), r#"duplicate key "id" at line 1, column 29, first at line 1, column 2"#);
    Ok(())
}
```

`read_required` and `read_optional` work for the Rust types listed on `ValueRef`, and for your own types if they implement `TryFrom<ValueRef<'_>>` with an error that a `ShapeError` converts into. `read_optional` returns `None` for `null` as well as for a missing key. Use `Vec<T>` for a list, `Vec<Option<T>>` if some of its items can be `null`, and `BTreeMap<String, T>` or `HashMap<String, T>` for an object with arbitrary keys.

You can't `read_required` a plain `Value`, because that conversion never fails. Write `get_required("meta")?.to_value()` instead. `Option<Value>` and `HashMap<String, Value>` work like any other type.

`get_required` and `get_optional` give you the JSON itself, which you can compare with a string, a `bool` or an integer, as in `order.get_required("status")? == "open"`.

If you're writing a server, `error.kind()` tells you whether the text wasn't JSON at all (a 400) or was JSON of the wrong shape (a 422).

### Reporting errors

A line and column are enough for a person with the file open. Another program usually wants the name of the field, so `path_in` gives you the path to it as a JSON Pointer ([RFC 6901](https://www.rfc-editor.org/rfc/rfc6901)). `{error:#}` prints the message without the location.

```rust
use jstrict::{Document, Error};

fn port(text: &str) -> Result<u16, Error> {
    let config = Document::parse(text)?;
    Ok(config.get_required("server")?.read_required("port")?)
}

fn main() {
    let text = r#"{"server": {"port": 80800}}"#;
    let error = port(text).unwrap_err();
    assert_eq!(error.to_string(), "expected a number that fits u16, found 80800 at line 1, column 21");
    let path = error.location().map(|at| at.path_in(text));
    assert_eq!(path.as_deref(), Some("/server/port"));
    assert_eq!(format!("{error:#}"), "expected a number that fits u16, found 80800");

    let error = port("{\"server\": {\"port\": 8080} // the default\n}").unwrap_err();
    assert_eq!(error.to_string(), "expected ',' or '}', found '/' (JSON has no comments) at line 1, column 27");
}
```

This works for syntax errors, failed lookups and types read through serde. Errors about a `Value` have no location, so parse into a `Document` if somebody is going to read them.

### Changing a value

Members you don't touch stay where they are, and numbers keep their spelling. The original whitespace and string escapes are gone, because a `Value` doesn't store them.

```rust
use jstrict::{Error, Number, Value};

fn main() -> Result<(), Error> {
    let mut account = Value::parse(r#"{"balance": 1234567890.12345678901234567890, "owner": {"active": true}}"#)?;

    let active = account.get_required_mut("owner")?.get_required_mut("active")?;
    assert!(*active == true);
    *active = false.into();
    assert_eq!(account.to_string(), r#"{"balance":1234567890.12345678901234567890,"owner":{"active":false}}"#);

    let balance: &Number = account.read_required("balance")?;
    assert_eq!(balance.as_str(), "1234567890.12345678901234567890");
    assert_eq!((balance.to_f64(), balance.to_f64_rounded()), (None, Some(1234567890.1234567)));
    Ok(())
}
```

`to_f64` returns a float only when the shortest text of that float is the same number. `read_required::<f64>` gives you the nearest float, just like `to_f64_rounded`. Integer types look at the value and not at the spelling, so `1e3` reads as 1000. To use a decimal type from another crate, pass it `as_str()`, and come back with `"0.10".parse::<NumberBuf>()`.

`Object` has `insert`, `push`, `insert_at`, `rename_key`, `retain`, `sort_keys`, and a separate `remove_` method for each way to handle a duplicate key. `Array` dereferences to a slice of values, and you change it like a `Vec`.

### Duplicate keys

RFC 8259 lets an object repeat a key, so there's no plain `get`. You pick the lookup that does what you want when it happens.

| Lookup | No member | One | Several |
|---|---|---|---|
| `get_required`, `read_required` | error | the value | error |
| `get_optional`, `read_optional` | `None` | the value | error |
| `get_last` | `None` | the value | the last value, which is what most parsers give you |
| `get_all` | nothing | the value | every value, in order |

`duplicates` lists the members of an object whose key already came up earlier, with their locations. To refuse such a text outright, parse it with `ParseOptions::reject_duplicate_keys`.

### Building and writing

`json!` takes a JSON literal with Rust values in it. A plain variable is moved, and anything behind a `&` is copied, whole `Vec`s and slices included. An `Option` becomes its contents or `null`. Floats have to go through `Value::try_from`, because a float can be NaN and JSON has no NaN.

```rust
use jstrict::{NonFinite, Value, json};

fn main() -> Result<(), NonFinite> {
    let (name, unit, tags) = ("roof".to_owned(), None::<String>, vec!["north", "outdoor"]);
    let sensor = json!({
        "name": &name,
        "unit": unit,
        "tags": &tags,
        "scale": 1.50,
        "reading": Value::try_from(281.5)?,
    });
    assert_eq!(sensor.to_string(), r#"{"name":"roof","unit":null,"tags":["north","outdoor"],"scale":1.50,"reading":281.5}"#);
    assert_eq!(format!("{:#}", json!({"id": 7})), "{\n  \"id\": 7\n}");
    Ok(())
}
```

`Display` writes compact JSON and `{:#}` indents it. Use `Format` for other indents, `write_to` for an `io::Write`, and `quoted` to write a single string if you're putting JSON together by hand.

### Comparing

```rust
use jstrict::{Document, ParseError, json};

fn main() -> Result<(), ParseError> {
    let ours = Document::parse(r#"{"id": 7, "size": 1.0}"#)?;
    let theirs = Document::parse(r#"{"size": 1, "id": 7}"#)?;

    // Neither the order of members nor the spelling of a number counts, and every digit does.
    assert_eq!(ours, theirs);
    assert_eq!(ours, json!({"id": 7, "size": 1}));
    // The same order and the same digits too, whatever the whitespace.
    assert!(!ours.is_identical(&theirs));
    Ok(())
}
```

This also means that `assert_eq!` won't catch a changed member order or a number that's spelled differently. If your test cares about those, use `is_identical` or compare the texts.

### Your own types

```sh
cargo add jstrict --features serde
```

`from_str` and `to_string` read and write your types directly, with no `Value` in between. A `NumberBuf` or `Value` field keeps every digit of its numbers. A `Box<RawValue>` field keeps the member's text exactly as it was, whitespace and escapes included.

```rust
use jstrict::{Error, NumberBuf, RawValue, Value};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Invoice {
    id: u32,
    total: NumberBuf,
    meta: Value,
    signed: Box<RawValue>,
}

fn main() -> Result<(), Error> {
    let text = r#"{"id":7,"total":1999.90,"meta":{"b":1.0,"a":[2e0]},"signed":{ "by" : "\u0061" }}"#;
    let invoice: Invoice = jstrict::from_str(text)?;
    assert_eq!(jstrict::to_string(&invoice)?, text);

    let error = jstrict::from_str::<Invoice>(r#"{"id": "7"}"#).map(|invoice| invoice.id).unwrap_err();
    assert_eq!(error.to_string(), "expected u32, found a string at line 1, column 8");
    Ok(())
}
```

Use `from_value` to read a type out of a `Document`, for example when the type borrows its strings or when you want `ParseOptions` to check the text first.

Stick to the functions of `jstrict` for types like this one, because `serde_json` rounds a decimal before `jstrict` ever sees it. If another library makes that call for you, see [Going to and from `serde_json`](#going-to-and-from-serde_json). The rules for `flatten` and untagged enums are in the docs of [`from_value`](https://docs.rs/jstrict/latest/jstrict/fn.from_value.html), and the ones for other formats are in the docs of [`Value`](https://docs.rs/jstrict/latest/jstrict/enum.Value.html).

### Signing

`canonical::to_string` gives you the same text for every spelling of the same JSON. **It rounds any number with more digits than a double can hold,** because RFC 8785 writes all numbers as doubles. Two documents with different long numbers can then end up with the same signature, so check for such numbers first.

```rust
use jstrict::{Document, Error, canonical};

fn main() -> Result<(), Error> {
    let doc = Document::parse(r#"{ "total": 1.50, "id": 7.0 }"#)?;
    assert!(doc.walk().filter_map(|value| value.as_number()).all(|number| number.to_f64().is_some()));
    assert_eq!(canonical::to_string(&doc)?, r#"{"id":7,"total":1.5}"#);
    Ok(())
}
```

`walk` goes through a value and everything inside it, in the order of the text and without recursion. Its `path` is the JSON Pointer to the value it returned last.

There are ten complete programs in [examples](examples/). [read_config](examples/read_config.rs) prints the line with the mistake and puts a mark under it, [canonical_form](examples/canonical_form.rs) hashes a document and refuses to round, and [duplicate_keys](examples/duplicate_keys.rs) goes through a whole document. Run any of them with `cargo run --example <name> --features serde`.

[examples/axum](examples/axum/) is a small axum service. Its `Json` extractor keeps every digit, limits what a client can send, and answers a bad request with the JSON Pointer of the field that's wrong. Start it with `cargo run --package jstrict-example-axum`.

## Features

Only `std` is on by default. Without it the crate still parses, edits, compares and writes JSON, but it always needs an allocator. Turning on a feature never changes what the rest of the code does.

| Feature | Default | What you get |
|---|---|---|
| `std` | yes | Everything that needs the standard library, such as `write_to` and `to_writer` for an `io::Write` |
| `serde` | no | `Serialize` and `Deserialize` for the crate's types, and `from_str`, `from_value`, `to_string`, `to_vec`, `to_writer` and the other functions for your own types. Needs serde 1.0.230 or later |

`jstrict` needs Rust 1.89.0 or later. If that goes up, it's in a minor release and never in a patch. You don't need a C compiler. To build without SIMD, set `RUSTFLAGS="--cfg jstrict_scalar"`.

## Correctness

- No text makes it panic, however deeply it's nested. Where a wrong argument can cause a panic, such as an index past the end, the docs of that method say so.
- Every operation takes time and memory linear in its input and output, whatever the input is. There are two exceptions: sorting, and indented output, which also grows with the depth of the value.
- What the parser accepts is checked against a slow parser that follows the grammar of RFC 8259 rule by rule. The two are compared on every text of up to five bytes drawn from a set of 20, on generated texts, and under a fuzzer.
- The conformance tests come from JSONTestSuite, the RFC 8785 data, the JSON tests of test262, the JSON Schema and JSON Patch suites, and the test files of other parsers.
- `unsafe` is denied except in the SIMD code, in the parser core, and where text that was just checked or written is turned into a `str` without checking it again. Each block says why it's sound. Miri runs the unit tests, and every SIMD kernel is tested against the portable code.
- CI runs the tests on x86_64, AArch64, i686 and big-endian s390x, and on Linux, macOS and Windows.
- Everything 1.x promises to keep has a test in [tests/frozen](tests/frozen/), and CI fails if one of those tests changes. See [Stability](#stability) for what that covers.

## Scope

`jstrict` reads one JSON value from a text in memory, up to 4 GiB. It doesn't read streams, several values in one text, or JSON with comments.

It refuses one thing that the grammar allows: an escape for half of a surrogate pair, such as `"\uD800"`. A Rust string can't hold that.

Types that go through serde can be 128 levels deep. Nothing else has a depth limit. If you write a `TryFrom<ValueRef<'_>>` for a type that contains itself, it calls itself once per level, so set a limit with `max_depth`.

Parsed JSON takes more memory than its text. A 79-byte text takes about 320 bytes as a `Value` and 540 as a `Document`. 200 kB of `[0,0,0,...]` takes 2 MB as a `Document`, and 7.6 MB while a `Value` is being built. So if a text comes from outside, limit its length before you parse it, and the number of values with `max_values`.

On `wasm32-unknown-unknown` and on targets without an operating system, the hash for large objects has no random seed. Someone who controls the keys can make lookups slow there.

## Comparison

This is what each crate does with its default features when you read into its own `Value`. The versions are `serde_json` 1.0.157, `sonic-rs` 0.5.12 and `simd-json` 0.19.0.

| | `jstrict` | `serde_json` | `sonic-rs` | `simd-json` |
|---|---|---|---|---|
| Duplicate keys | keeps every member | keeps the last one | keeps every member | keeps every member up to 32, else the last one |
| Member order | kept | sorted by key, or kept with `preserve_order` | kept | kept up to 32 members |
| `1.50` and `1e2` | as written | `1.5` and `100.0` | `1.5` and `100.0` | `1.5` and `100.0` |
| A decimal with more digits than an `f64` | every digit | rounded, or every digit with `arbitrary_precision` | rounded, or every digit in a `RawNumber` | rounded |
| An integer past 64 bits | every digit | rounded | rounded | an error |
| `1` and `1.0` | equal | different | different | different |
| Location of a value | line and column in a `Document` | none | none | none |
| Nesting depth | no limit, or `max_depth` | 127 | 254 | 1,024 |
| Several values in one text | an error | can be read | can be read | an error |

You're better off with another crate in these cases:

- You only read and write your own types, and you don't need exact decimals or duplicate keys. [`serde_json`](https://crates.io/crates/serde_json) works with more crates, and it can read from an `io::Read`.
- You need a few fields out of a large text. [`sonic-rs`](https://crates.io/crates/sonic-rs) finds a field by its path and skips the rest, while `jstrict` always reads the whole text.

### Going to and from `serde_json`

A type with a `Value` or `NumberBuf` field works with every serde format, but `serde_json` rounds a decimal before `jstrict` sees it, and `jstrict` refuses a number that may have been rounded. So if your web framework reads bodies through `serde_json`, it fails at the first decimal in such a field. Take the raw bytes of the body and use these instead, as the [axum example](examples/axum/src/json.rs) does:

| Call | Fails on | Use instead |
|---|---|---|
| `serde_json::from_str::<T>(text)` | every decimal in such a field, even `1.5` | `jstrict::from_str`, or `from_slice` for bytes |
| `serde_json::to_string(&t)` | a number in such a field that no `f64` or integer type can represent | `jstrict::to_string` |

To get a `serde_json::Value`, call `serde_json::to_value(&value)?`. You lose duplicate keys and the spelling of numbers, and a number it can't hold is an error. `Value::parse(other.to_string())?` goes the other way. If you want to keep the whole text inside a `serde_json` type, use `serde_json::value::RawValue::from_string(value.to_string())`.

Most types come out the same with both crates. These are the differences you're most likely to run into:

- Integer types accept `1.0` and `1e3` in `jstrict`, because it looks at the value of a number and not at its spelling.
- NaN and the infinities are errors in `jstrict`. `serde_json` writes them as `null`.
- Floats are written the way ECMAScript does it, so `1.0` becomes `1` and `1e16` becomes `10000000000000000`.
- To read a type that borrows its strings, use `from_value(&document)`. That works even when a string has an escape in it.

## Stability

`jstrict` follows [Semantic Versioning](https://semver.org), and 1.x is meant to last. A minor release can add items, options and variants of `#[non_exhaustive]` enums, and it can start accepting something that used to be an error.

Don't rely on the wording of an error message or of `Debug` output, on the value of a hash, on the size of a type in memory, or on how long something takes. Any release can change those. What does hold is that an error never shows the contents of a string, apart from the name of an enum variant and whatever your own code puts into it.

## Documentation

The API reference is on [docs.rs](https://docs.rs/jstrict). If you want to contribute, the [contributing guide](CONTRIBUTING.md) covers the setup and the checks that a pull request has to pass.

## Community

Bugs and feature requests go in [issues](https://github.com/mskvarc/jstrict/issues), questions in [discussions](https://github.com/mskvarc/jstrict/discussions). Please report vulnerabilities privately, as described in the [security policy](SECURITY.md). Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE.md) or the [MIT licence](LICENSE-MIT.md), at your option.

The [axum example](examples/axum/) is under [MIT No Attribution](examples/axum/LICENSE.md) instead, so you can copy it into your own service without keeping a notice.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
