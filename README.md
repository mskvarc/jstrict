# `jstrict`

`jstrict` reads, changes, compares and writes JSON. It keeps the order of members, duplicate keys and every digit of a number. If you read `{"to": "a", "amount": 0.10, "to": "b"}` and write it again, both `to` members are still there in the same order, and the amount is still `0.10`.

It accepts JSON as RFC 8259 defines it, without comments, trailing commas or other extensions. A parse error has the line and the column, and no input makes the parser panic. `jstrict` works without the standard library but needs an allocator, and it uses SIMD on AArch64 and x86-64.

<!-- badges: alloc rfc/8259 rfc/8785 rfc/6901 rfc/7396 ci/corpus -->

<p>
  <a href="https://crates.io/crates/jstrict"><img alt="latest version on crates.io" src="https://img.shields.io/crates/v/jstrict?style=plastic&amp;labelColor=14284c&amp;label=crates.io&amp;color=005fb9"></a>
  <a href="https://docs.rs/jstrict"><img alt="documentation on docs.rs" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=docs&amp;message=docs.rs&amp;color=005fb9"></a>
  <a href="#licence"><img alt="licence" src="https://img.shields.io/crates/l/jstrict?style=plastic&amp;labelColor=14284c&amp;label=licence&amp;color=1f7a37"></a>
  <a href="#stability"><img alt="oldest supported rust version" src="https://img.shields.io/crates/msrv/jstrict?style=plastic&amp;labelColor=14284c&amp;label=rust&amp;color=b45309"></a>
  <a href="#features"><img alt="supports no_std + alloc" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=supports&amp;message=no_std+%2B+alloc&amp;color=b45309"></a>
  <br>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/tests.yaml?query=branch%3Amain"><img alt="tests" src="https://img.shields.io/github/actions/workflow/status/mskvarc/jstrict/tests.yaml?style=plastic&amp;labelColor=14284c&amp;branch=main&amp;event=push&amp;label=tests"></a>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/miri.yaml?query=branch%3Amain"><img alt="miri" src="https://img.shields.io/github/actions/workflow/status/mskvarc/jstrict/miri.yaml?style=plastic&amp;labelColor=14284c&amp;branch=main&amp;event=push&amp;label=miri"></a>
  <a href="https://github.com/mskvarc/jstrict/actions/workflows/corpus.yaml?query=branch%3Amain"><img alt="corpus" src="https://img.shields.io/github/actions/workflow/status/mskvarc/jstrict/corpus.yaml?style=plastic&amp;labelColor=14284c&amp;branch=main&amp;event=push&amp;label=corpus"></a>
  <a href="https://www.rfc-editor.org/rfc/rfc8259"><img alt="implements rfc 8259" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=rfc&amp;message=8259&amp;color=6f42c1"></a>
  <a href="https://www.rfc-editor.org/rfc/rfc8785"><img alt="implements rfc 8785" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=rfc&amp;message=8785&amp;color=6f42c1"></a>
  <a href="https://www.rfc-editor.org/rfc/rfc6901"><img alt="implements rfc 6901" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=rfc&amp;message=6901&amp;color=6f42c1"></a>
  <a href="https://www.rfc-editor.org/rfc/rfc7396"><img alt="implements rfc 7396" src="https://img.shields.io/static/v1?style=plastic&amp;labelColor=14284c&amp;label=rfc&amp;message=7396&amp;color=6f42c1"></a>
</p>

**Use** &nbsp;[Getting&nbsp;started](#getting-started) · [Types](#choose-a-type) · [Read](#read-text-from-outside) · [Errors](#show-where-a-mistake-is) · [Change](#change-a-value) · [Duplicate&nbsp;keys](#handle-duplicate-keys) · [Tokens](#read-without-a-tree) · [Write](#build-and-write) · [Compare](#compare) · [Serde](#read-and-write-your-own-types) · [Sign](#sign-or-hash) · [`serde_json`](#use-it-beside-serde_json) · [Examples](#complete-examples)<br>
**Details** &nbsp;[Why&nbsp;`jstrict`](#why-jstrict) · [Where&nbsp;it&nbsp;fits](#where-it-fits) · [Comparison](#comparison) · [Standards](#standards) · [Features](#features) · [Stability](#stability) · [Correctness](#correctness) · [Benchmarks](#benchmarks)<br>
**Project** &nbsp;[Community](#community) · [Licence](#licence)

## Getting started

```bash
cargo add jstrict
```

Parse a text into a `Document`, and read each member straight into the type you need.

```rust
use jstrict::{Document, Error};

fn main() -> Result<(), Error> {
    let text = r#"{"id": "a7", "quantity": 2, "note": null}"#;
    let order = Document::parse(text)?;

    let id: &str = order.read_required("id")?;
    let quantity: u32 = order.read_required("quantity")?;
    let note: Option<&str> = order.read_optional("note")?;
    assert_eq!((id, quantity, note), ("a7", 2, None));

    let error = order.read_required::<u32>("id").unwrap_err();
    assert_eq!(
        error.to_string(),
        "expected a number, found a string at line 1, column 8"
    );
    Ok(())
}
```

If your types derive `Deserialize`, you can [read them directly](#read-and-write-your-own-types). The full API is on [docs.rs](https://docs.rs/jstrict). There are also [complete examples](#complete-examples) for tasks that need more than one call.

## Why `jstrict`

I wrote `jstrict` to have a correct JSON parser that I can build other standards on, such as JSON-LD. I also wanted it to be fast.

Such a standard can be stricter than JSON itself. JSON-LD, for example, [doesn't allow](https://www.w3.org/TR/json-ld11/#json-ld-grammar) an object with a duplicate key. To refuse such an object, you need a parser that tells you about duplicate keys.

`jstrict` runs in [Andromeda](https://andromeda.skvarc.com), an open-source context broker that I also write.

## Usage

### Choose a type

| Type | What it is for |
|---|---|
| `Document` | Reading a text. It knows the line and column of every value |
| `Value` | Changing JSON, or building it with `json!` |
| `ValueRef` | Functions that read a `Document` or a `Value` |
| `RawValue` | JSON that you pass on exactly as it was written |
| `Reader` | Going through a text once, token by token |
| Your own types | `from_str` and `to_string`, with the `serde` feature |

If you write a function that reads JSON, let it take `impl Into<ValueRef<'_>>`. You can then call it with a `&Document` or a `&Value`.

### Read text from outside

With `ParseOptions`, you set limits for JSON from outside. `read_required` returns an error if an integer doesn't fit its type, and it can read a list into a `Vec`.

```rust
use jstrict::{Error, ParseOptions};

const REQUEST: ParseOptions = ParseOptions::new()
    .reject_duplicate_keys()
    .max_depth(64)
    .max_values(10_000);

struct Order {
    id: String,
    quantity: u32,
    tags: Vec<String>,
}

fn read_order(body: &[u8]) -> Result<Order, Error> {
    let order = REQUEST.parse_document(body)?;
    Ok(Order {
        id: order.read_required("id")?,
        quantity: order.read_required("quantity")?,
        tags: order.read_required("tags")?,
    })
}

fn main() -> Result<(), Error> {
    let order = read_order(br#"{"id": "a7", "quantity": 2, "tags": ["new"]}"#)?;
    assert_eq!((order.id.as_str(), order.quantity), ("a7", 2));
    assert_eq!(order.tags, ["new"]);

    let error = read_order(br#"{"id": "a7", "id": "a8"}"#).err().unwrap();
    assert_eq!(
        error.to_string(),
        r#"duplicate key "id" at line 1, column 14, first at line 1, column 2"#
    );
    Ok(())
}
```

`read_optional` returns `None` if the key is missing or its value is `null`. To read a type of your own, implement `TryFrom<ValueRef<'_>>` for it. `get_required` and `get_optional` return the value without converting it, and `pointer("/items/0/price")` follows a JSON Pointer.

In a server, look at `error.kind()`. `Parse` means that the body isn't JSON or that one of your options refuses it, so answer with a 400. `Shape` and `Serde` mean that the content is wrong, so answer with a 422.

Limit the length of a text before you parse it, because parsed JSON can take many times the memory of its text. On a 64-bit computer, the 41 bytes under [Getting started](#getting-started) take about 340 bytes as a `Value` and 460 as a `Document`. A list of zeros with 200&nbsp;kB takes 3.4&nbsp;MB as a `Value` and 2&nbsp;MB as a `Document`.

### Show where a mistake is

A person with the file open needs the line and the column. A program often needs the path of the field, and `path_in` returns it as a JSON Pointer.

```rust
use jstrict::{Document, Error};

fn port(text: &str) -> Result<u16, Error> {
    let config = Document::parse(text)?;
    Ok(config.get_required("server")?.read_required("port")?)
}

fn main() {
    let text = r#"{"server": {"port": 80800}}"#;
    let error = port(text).unwrap_err();
    assert_eq!(
        error.to_string(),
        "expected a number that fits u16, found 80800 at line 1, column 21"
    );

    let path = error.location().map(|at| at.path_in(text));
    assert_eq!(path.as_deref(), Some("/server/port"));
}
```

You get a location and a path for broken JSON, for a missing or wrong member, and for types that you read through serde. For a missing member, they point to the object that should have it. An error from reading a member of a `Value` has no location, so use a `Document` if someone is going to read the message.

Error messages don't show the contents of strings, because they often end up in logs. There are two exceptions. One is the name of an enum variant that your type doesn't have, and the other is a message that your own type writes. A message can also show a key, a number or the character where the text stops being JSON. `error.redacted()` leaves out everything that comes from the JSON.

### Change a value

A `Value` keeps the order of members and the spelling of numbers. It doesn't store whitespace or the way a string was escaped.

```rust
use jstrict::{Error, Number, Value};

fn main() -> Result<(), Error> {
    let text = r#"{"balance": 1234567890.12345678901234567890, "open": true}"#;
    let mut account = Value::parse(text)?;

    *account.get_required_mut("open")? = false.into();
    assert_eq!(
        account.to_string(),
        r#"{"balance":1234567890.12345678901234567890,"open":false}"#
    );

    let balance: &Number = account.read_required("balance")?;
    assert_eq!(balance.to_f64(), None);
    assert_eq!(balance.to_f64_rounded(), Some(1234567890.1234567));
    Ok(())
}
```

`to_f64` returns a float only if you get the same number again when you write that float. `to_f64_rounded` and `read_required::<f64>` return the nearest one. For a decimal type of another crate, parse the text from `as_str()`. To turn its text back into a number, use `"0.10".parse::<NumberBuf>()`.

An `Object` has methods such as `insert`, `rename_key` and `sort_keys`, and you change an `Array` like a `Vec`. `merge_patch` applies a JSON Merge Patch.

### Handle duplicate keys

RFC 8259 doesn't forbid duplicate keys, so there is no plain `get`. Pick the method by what should happen if no member has the key, or if several do. The `get_` methods return the value, and the `read_` methods also convert it.

| Method | No member | Several |
|---|---|---|
| `get_required`, `read_required` | an error | an error |
| `get_optional`, `read_optional` | `None` | an error |
| `get_last` | `None` | the last value |
| `get_all` | nothing | all values, in order |

`get_last` and `get_all` aren't methods of `Document`, so call them on `document.root()`. All of these methods return an error if the value isn't an object.

`duplicates` lists the members of an object whose key an earlier member already has. `ParseOptions::reject_duplicate_keys` refuses a text with a duplicate key at any depth.

### Read without a tree

A `Reader` goes through the tokens of a text and reports the same errors as a parser. It keeps a copy of the text and a note for each array and object that is still open, so its memory doesn't grow with the number of values. After a key, `read_raw` returns the whole value of that member as it was written. To skip the value, call `read_raw()?` and ignore what it returns.

```rust
use jstrict::{ParseError, RawValue, Reader, Token};

/// Returns the payload of a message, exactly as it was sent.
fn payload(message: &str) -> Result<Option<&RawValue>, ParseError> {
    let mut payload = None;
    let mut reader = Reader::new(message);
    while let Some(token) = reader.next() {
        if let Token::Key(key) = token? {
            let value = reader.read_raw()?;
            if key == "payload" {
                payload = Some(value);
            }
        }
    }
    Ok(payload)
}

fn main() -> Result<(), ParseError> {
    let message = r#"{"id": 7, "payload": { "total": 1.50 }}"#;
    let payload = payload(message)?.map(RawValue::as_str);
    assert_eq!(payload, Some(r#"{ "total": 1.50 }"#));
    Ok(())
}
```

If a file has one JSON text on each line, parse each of `text.lines()`. A line break inside a string is always written as an escape, so it never splits a text.

### Build and write

`json!` takes a JSON literal with Rust values in it. A variable is moved into the value, and what is behind a `&` is copied. JSON has no NaN, so convert a float variable with `Value::try_from`.

```rust
use jstrict::{NonFinite, Value, json};

fn main() -> Result<(), NonFinite> {
    let (name, unit) = ("roof".to_owned(), None::<String>);
    let sensor = json!({
        "name": name,
        "unit": unit,
        "scale": 1.50,
        "reading": Value::try_from(281.5)?,
    });
    assert_eq!(
        sensor.to_string(),
        r#"{"name":"roof","unit":null,"scale":1.50,"reading":281.5}"#
    );
    assert_eq!(format!("{:#}", json!({"id": 7})), "{\n  \"id\": 7\n}");
    Ok(())
}
```

`{:#}` indents by two spaces, and `Format` has other layouts. `write_to` writes to an `io::Write`, and `quoted` writes a single string.

### Compare

With `==`, two values are equal if their JSON means the same. The order of members doesn't matter, and `1.0` equals `1`. No number is rounded for this, so `0.1` and `0.10000000000000000001` are different. `is_identical` also compares the order of members and the spelling of numbers.

```rust
use jstrict::{Document, ParseError, json};

fn main() -> Result<(), ParseError> {
    let ours = Document::parse(r#"{"id": 7, "size": 1.0}"#)?;
    let theirs = Document::parse(r#"{"size": 1, "id": 7}"#)?;

    assert_eq!(ours, theirs);
    assert_eq!(ours, json!({"id": 7, "size": 1}));
    assert!(!ours.is_identical(&theirs));
    Ok(())
}
```

So `assert_eq!` doesn't notice when a member moves or `1.0` becomes `1`. If that matters in a test, use `is_identical` or compare the texts.

### Read and write your own types

```bash
cargo add jstrict --features serde
```

`from_str` and `to_string` read and write types that derive `Deserialize` and `Serialize`. A `NumberBuf` or `Value` field keeps every digit, and a `Box<RawValue>` field keeps the text of the member as it was.

Behind `#[serde(flatten)]` and in an untagged or internally tagged enum, serde puts the data into a buffer of its own first. A number then keeps its value but not its spelling, so `1.50` becomes `1.5`. A `Box<RawValue>` loses the whitespace too.

```rust
use jstrict::{Error, NumberBuf, Value};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Invoice {
    id: u32,
    total: NumberBuf,
    meta: Value,
}

fn main() -> Result<(), Error> {
    let text = r#"{"id":7,"total":1999.90,"meta":{"b":1.0,"a":[2e0]}}"#;
    let invoice: Invoice = jstrict::from_str(text)?;
    assert_eq!(jstrict::to_string(&invoice)?, text);

    let error = jstrict::from_str::<Invoice>(r#"{"id": "7"}"#);
    assert_eq!(
        error.err().unwrap().to_string(),
        "expected u32, found a string at line 1, column 8"
    );
    Ok(())
}
```

`from_value` reads a type from a `Document`. Use it if the type borrows its strings, or if you want `ParseOptions` to check the text first.

Types can be nested 128 levels deep through serde. If you write a `TryFrom<ValueRef<'_>>` for a type that contains itself, set a limit with `max_depth`. Parsing, comparing and writing a value have no limit on depth.

### Sign or hash

`canonical::to_string` writes the form of RFC 8785, which is the same for every spelling of the same JSON. The RFC treats every number as a double, so a number with more digits is rounded. Two documents that differ only in such a number can then have the same signature, so check for such numbers before you sign. A duplicate key is an error, and so is a number past the range of a double.

```rust
use jstrict::{Document, Error, canonical};

fn main() -> Result<(), Error> {
    let doc = Document::parse(r#"{ "total": 1.50, "id": 7.0 }"#)?;

    let mut numbers = doc.walk().filter_map(|value| value.as_number());
    assert!(numbers.all(|number| number.to_f64().is_some()));

    assert_eq!(canonical::to_string(&doc)?, r#"{"id":7,"total":1.5}"#);
    Ok(())
}
```

`walk` visits a value and everything in it, in the order of the text.

### Use it beside `serde_json`

Types with a `Value` or `NumberBuf` field also work with other serde formats that describe themselves, such as [`serde_json`](https://crates.io/crates/serde_json). But a text format can round a decimal before `jstrict` sees it. So `jstrict` returns an error for a decimal from such a format, because digits may be missing. The same happens in a web framework that reads bodies with `serde_json`. Take the bytes of the body instead, as the [service for `axum`](examples/axum/src/json.rs) does.

Read such a type with `jstrict::from_str`, or with `from_slice` if you have bytes. A type that borrows its strings needs `from_value`. Write it with `jstrict::to_string`.

`serde_json::to_value(&value)` converts a `Value` into a `serde_json::Value`, and `Value::parse(other.to_string())` converts it back. With the default features of `serde_json`, the first step loses duplicate keys, the order of members and the spelling of numbers. A number that `serde_json` can't hold is an error.

Most types get the same result from both crates. These are the differences you are most likely to see.

- An integer type also accepts `1.0` and `1e3` in `jstrict`, because their value is an integer.
- `jstrict` returns an error for NaN and infinity, and `serde_json` writes `null`.
- `jstrict` writes the float `1.0` as `1`, as JavaScript does.
- An `f64` is the nearest float in `jstrict`. With `serde_json`, the last bit can differ unless you turn on its feature `float_roundtrip`.

Where serde uses its [buffer](#read-and-write-your-own-types), `jstrict` is stricter. An integer type refuses `1.0` there, and an `f64` refuses a number that it can't hold exactly.

### Complete examples

Each of these programs answers one question and points out a mistake that is easy to make. The command `cargo run --all-features --example read_config` runs the first one.

- [Show the line with the mistake in a configuration file](examples/read_config.rs)
- [Read a request without serde, and tell a 400 from a 422](examples/read_fields.rs)
- [Change a setting and leave the rest of a file alone](examples/change_value.rs)
- [Read amounts without losing a digit](examples/exact_numbers.rs)
- [Find duplicate keys at every depth](examples/duplicate_keys.rs)
- [Hash JSON so that the spelling doesn't matter](examples/canonical_form.rs)
- [Find every link in JSON of any shape](examples/walk_document.rs)
- [Pass on parts of a message without describing them](examples/own_types.rs)

There is also a small [service for `axum`](examples/axum/) that answers a bad request with the path to the mistake.

## Where it fits

`jstrict` is a good fit in these cases.

- You pass on, store or edit JSON that others wrote, and no member and no digit may get lost. `serde_json` has features that keep the order of members and all digits, but it keeps only the last of two duplicate keys.
- You check the content of a file after you have parsed it, and want to say where the wrong value is. A `Document` still knows the line and column of every value.
- You build another standard on top of JSON, and need to know about duplicate keys or compare numbers by their value.
- You read or compare a lot of JSON without describing it in types. Take 100 million of the sensor documents under [Benchmarks](#benchmarks). One core reads them and uses every value in about five minutes with `jstrict`, and in about 19 minutes with `serde_json`.

Something else is a better fit in these cases.

- You only read and write your own types, and don't need exact decimals. [`serde_json`](https://crates.io/crates/serde_json) works with more crates, and it can read from an `io::Read`. `jstrict` needs the whole text in memory. You also won't notice the difference in speed in a server with a thousand small requests a second.
- You need a few fields of a large text. [`sonic-rs`](https://crates.io/crates/sonic-rs) finds a field by its path and doesn't read the rest. It expects valid JSON, so it can miss a mistake. A `Reader` can stop early too, but it checks everything before the field.
- Your files have comments or trailing commas. Use [`jsonc-parser`](https://crates.io/crates/jsonc-parser) for JSON with comments, or [`json5`](https://crates.io/crates/json5) for JSON5.
- You read a text of 4&nbsp;GiB or more. `jstrict` refuses it.

## Comparison

This is what each crate does with its default features when it reads a text into its own `Value`. The versions are `serde_json` 1.0.157, `sonic-rs` 0.5.12 and [`simd-json`](https://crates.io/crates/simd-json) 0.19.0.

| | `jstrict` | `serde_json` | `sonic-rs` | `simd-json` |
|---|---|---|---|---|
| Duplicate keys | keeps all | keeps the last one | keeps all | keeps all in an object of up to 32 members, else the last one |
| Order of members | kept | sorted by key, or kept with `preserve_order` | kept | kept in an object of up to 32 members |
| `1.50` and `1e2` | as written | `1.5` and `100.0` | `1.5` and `100.0` | `1.5` and `100.0` |
| More digits than an `f64` has | kept | rounded, or kept with `arbitrary_precision` | rounded, or kept in a `RawNumber` | rounded |
| An integer past 64 bits | kept | rounded | rounded | an error |
| `1` and `1.0` | equal | different | different | different |
| Location of a value | line and column in a `Document` | only in errors | only in errors | only in errors |
| Depth | no limit, or `max_depth` | 127, or no limit with `unbounded_depth` | 254 | 1,024, or what you set in `Buffers` |
| Several values in one text | an error | an error, or read by `StreamDeserializer` | an error, or read by `StreamDeserializer` | an error |

## Standards

| Standard | What `jstrict` covers |
|---|---|
| [RFC&nbsp;8259](https://www.rfc-editor.org/rfc/rfc8259) | The grammar of JSON, which is the same as in ECMA-404 |
| [RFC&nbsp;8785](https://www.rfc-editor.org/rfc/rfc8785) | Canonical output for signatures and hashes |
| [RFC&nbsp;6901](https://www.rfc-editor.org/rfc/rfc6901) | JSON Pointer, for lookups and for the path of an error |
| [RFC&nbsp;7396](https://www.rfc-editor.org/rfc/rfc7396) | JSON Merge Patch |
| [RFC&nbsp;6902](https://www.rfc-editor.org/rfc/rfc6902#section-4.6) | When two values are equal. The patches themselves aren't implemented |
| [ECMA-262](https://tc39.es/ecma262/#sec-numeric-types-number-tostring) | How a float is written, except for negative zero |

`canonical` has the output of RFC 8785, and `Location::path_in` returns the path of an error. Lookups, merge patches and comparisons are methods of `Value`, and most of them also of `Document` and `ValueRef`.

`jstrict` refuses two things that the grammar of RFC 8259 allows. One is an escape for half of a surrogate pair, such as `"\ud800"`, because a Rust string can't hold it. The other is a text of 4&nbsp;GiB or more.

RFC 8259 leaves some questions open, and parsers answer them differently. The [details for each standard](docs/standards.md) show what `jstrict` does with unusual input, and which section decides it.

## Features

| Feature | What it adds |
|---|---|
| `std` | Writing to an `io::Write`, and reading an object into a `HashMap` |
| `serde` | `Serialize` and `Deserialize` for the types of the crate, and `from_str`, `to_string` and the like for your own |

`std` is on by default. With default features off, `jstrict` still needs an allocator, and the rest of the crate works the same. No build needs a C compiler. The `serde` feature needs serde 1.0.230 or later.

Objects with many members have a hash table for lookups. Its seed is random, so it is hard to choose keys that make lookups slow. On `wasm32-unknown-unknown`, and without `std` on systems where a program always has the same addresses, the seed is the same in every run. Somebody who chooses the keys can slow down lookups there, so limit the length of a text from outside.

## Stability

`jstrict` follows [Semantic Versioning](https://semver.org). It needs Rust 1.89.0 or later, and I only raise that in a minor release.

A minor release can also add items and options, and it can accept something that was an error before. Invalid JSON stays an error. The behaviour that 1.x keeps has tests in [`tests/frozen`](tests/frozen/), and CI checks that none of them changes from one release to the next.

Any release can change the wording of an error message, the `Debug` output, the value of a hash, the size of a type in memory, and how long something takes.

## Correctness

`jstrict` is tested with more than a thousand conformance cases, among them those of JSONTestSuite, JSON Schema and test262. The tests also read more than 8,000 other JSON files, most of them from real projects. The sources are in the [list of test data](tests/data/sources.md) and in the [script that downloads the larger ones](tests/corpus/fetch.sh).

- A slow parser follows the grammar of RFC 8259 rule by rule. The fast one is compared with it on every text of up to five bytes that 20 different bytes can form, on generated texts, and by fuzzing.
- Every SIMD version is tested against the portable code.
- The tests run on Linux, macOS and Windows, and on x86-64, AArch64, i686 and big-endian s390x.
- `unsafe` is denied by default. It is allowed in the SIMD code, in the parser, in the storage of documents and values and the references to them, and for text that has already been checked. Miri runs the unit tests.
- No text makes `jstrict` panic or overflow the stack. If a text is twice as long, an operation takes about twice as long, except for sorting and indenting.

## Benchmarks

I measured these times on an Intel Core i9-9980HK at 2.4&nbsp;GHz. Lower is better. The tweets are `twitter.json`, a file of 632&nbsp;kB that many JSON benchmarks use. The sensor documents are generated. Each has 1.3&nbsp;kB and a few measurements.

<!-- table: short Read_and_use_every_value read_use:twitter read_use:sensor -->

| Read and use every value | Tweets | A sensor |
|---|--:|--:|
| **`jstrict`** | **633&nbsp;µs** | **2,841&nbsp;ns** |
| `simd-json` 0.19.0 | 918&nbsp;µs | 3,893&nbsp;ns |
| `sonic-rs` 0.5.12 | 1,855&nbsp;µs | 4,429&nbsp;ns |
| `serde_json` 1.0.157 | 4,430&nbsp;µs | 11,520&nbsp;ns |

<!-- /table -->

<!-- table: short Read_into_a_struct read_type:twitter read_type:sensor -->

| Read into a struct | Tweets | A sensor |
|---|--:|--:|
| **`jstrict`** | **913&nbsp;µs** | **3,732&nbsp;ns** |
| `simd-json` 0.19.0 | 1,179&nbsp;µs | 5,018&nbsp;ns |
| `sonic-rs` 0.5.12 | 1,751&nbsp;µs | 4,590&nbsp;ns |
| `serde_json` 1.0.157 | 2,309&nbsp;µs | 6,527&nbsp;ns |

<!-- /table -->

<!-- table: short Write_a_value write_value:twitter write_value:sensor -->

| Write a value | Tweets | A sensor |
|---|--:|--:|
| **`jstrict`** | **267&nbsp;µs** | **1,195&nbsp;ns** |
| `sonic-rs` 0.5.12 | 592&nbsp;µs | 3,615&nbsp;ns |
| `serde_json` 1.0.157 | 812&nbsp;µs | 3,616&nbsp;ns |
| `simd-json` 0.19.0 | 962&nbsp;µs | 4,512&nbsp;ns |

<!-- /table -->

<!-- table: short Compare_two_values equal:twitter equal:sensor -->

| Compare two values | Tweets | A sensor |
|---|--:|--:|
| **`jstrict`** | **144&nbsp;µs** | **1,093&nbsp;ns** |
| `serde_json` 1.0.157 | 466&nbsp;µs | 2,161&nbsp;ns |
| `simd-json` 0.19.0 | 613&nbsp;µs | 1,703&nbsp;ns |
| `sonic-rs` 0.5.12 | 3,134&nbsp;µs | 6,381&nbsp;ns |

<!-- /table -->

`jstrict` keeps a number as text and converts it when you ask for it. The other crates convert it while they read, unless you turn on a feature or pick a type that keeps the text. So the first table measures reading a text and then using every value in it.

On an Apple M3 Max, `jstrict` also has the lowest time in each of these columns. Other crates can be faster with texts of a few bytes, with strings that have escapes and with lists of decimals. They also read some texts faster into a tree that you can change.

Some libraries for C and C++ are faster than `jstrict` in places. On the i9, the faster of [simdjson](https://github.com/simdjson/simdjson) 5.6.0 and [yyjson](https://github.com/ibireme/yyjson) 0.13.0 takes 7% to 19% less time to read these two inputs and use every value. To read them into your own types, the faster of simdjson and [glaze](https://github.com/stephenberry/glaze) 9.1.0 takes about a quarter less.

All of these crates are quick, and even the slowest one here reads a thousand sensor documents in about 12&nbsp;ms. The difference matters if you process a lot of JSON.

The [full benchmark results](docs/benchmarks.md) cover both CPUs, libraries for C and C++, more documents and the cases where others are faster. The program behind these tables isn't published yet.

### What makes it fast

Most strings in JSON are short. In `twitter.json`, two thirds of all keys and strings have 16 bytes or fewer, and in the sensor documents nine out of ten do. Less than 2% have an escape. `jstrict` is built for that kind of text first.

- `jstrict` tests 8 or 16 bytes of a string at once, and 64 at a time in a long one. For most strings, one or two such steps find the end and show that there is no escape.
- In an indented text, the next line usually starts in the same column as the last one. `jstrict` looks there first for whatever comes next, and checks afterwards that only whitespace came before it.
- `jstrict` puts everything in a parsed `Value` into a few large pieces of memory. That takes few allocations, and dropping it doesn't visit the values in it.
- On x86-64, `jstrict` checks once whether the CPU has AVX2, and then uses it to read a text into a `Document` or a `Value`. With short strings that gains 11% at most, as the [times for older CPUs](docs/benchmarks.md#older-x86-cpus) show. On targets other than x86-64 and AArch64, it works with 8 bytes at a time.

The [design of the SIMD code](docs/simd.md) describes this in more detail, and also what didn't work.

## Community

- Ask questions in [discussions](https://github.com/mskvarc/jstrict/discussions).
- Report bugs and suggest features in [issues](https://github.com/mskvarc/jstrict/issues). If something is slower than it should be, that belongs there too.
- [Contributing](CONTRIBUTING.md) covers the setup and the checks that a pull request has to pass.
- Please report security problems privately, as the [security policy](SECURITY.md) explains.

Everyone here follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE.md) or the [MIT licence](LICENSE-MIT.md), at your option.

The [service for `axum`](examples/axum/) is under [MIT No Attribution](examples/axum/LICENSE.md) instead, so you can copy it into your own project without a notice.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
