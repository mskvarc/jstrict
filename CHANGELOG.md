# Changelog

## [1.0.0](https://github.com/mskvarc/jstrict/releases/tag/v1.0.0) - 2026-12-27

### Highlights

`jstrict` 1.0 is written from scratch, with a new API.

- `Document` is a parsed text. It's read-only, and it knows the line and column of every value. `Value` is the type you change. A function that takes a `ValueRef` reads both, so you write your reading code once.
- `read_required` and `read_optional` read a member straight into a Rust type. An integer that doesn't fit is an error and never gets truncated.
- Errors say what's wrong and where, as in `expected a number that fits u16, found 80800 at line 2, column 11`. `path_in` turns the location into a JSON Pointer, for a program that wants the name of the field.
- An object can repeat a key, so there's no plain `get`. `get_required` and `get_optional` return an error for a duplicate key, `get_last` returns the last value, and `get_all` returns every one.
- `==` follows RFC 6902 section 4.6 and JSON Schema, so `1.0` equals `1` and the order of members doesn't matter. `is_identical` compares the order and the spelling too.
- A `Number` keeps every digit of its text. `to_f64` returns a float only if no digit is lost, and `to_f64_rounded` returns the nearest one.
- `ParseOptions` refuses duplicate keys and limits the depth of a text and the number of its values. You can keep one in a constant.
- `canonical::to_string` writes the RFC 8785 form, for signatures and hashes. It returns an error where RFC 8785 has no form for a value.
- With the `serde` feature, `from_str`, `to_string`, `to_writer` and the other functions read and write your own types, with no `Value` in between. A `NumberBuf` or `Value` field keeps every digit, and a `Box<RawValue>` field keeps the text exactly as it was.
- No text makes it panic, however deeply it's nested. Only types that go through serde have a depth limit, which is 128 levels.
- It works without `std` if you have an allocator, and it doesn't need a C compiler. The parser uses SIMD on AArch64 and x86-64, on stable Rust and without a feature.

1.x is meant to last. Everything it promises to keep has a test in `tests/frozen`, and CI fails if one of those tests changes.

### Upgrade notes

These changes compile and give another result, so check your code for them first.

- `==` and `Hash` go by what the JSON means. In 0.16 the order of members and the spelling of numbers counted, so a `HashSet` of `1`, `1.0` and `1e0` had three items, and now it has one. Use `is_identical` for the old comparison.
- Floats are written the way ECMAScript does it. `Value::try_from(1e16)` wrote `1e16` and writes `10000000000000000`, and `1e21` becomes `1e+21`. Check this if you store or hash the text.
- `json!` keeps the spelling of a number, so `json!(1.50)` writes `1.50`, where it wrote `1.5`.
- `{:#}` indents a `Value`. In 0.16 it wrote the same text as `{}`.
- `to_value` returns an error for NaN and the infinities, which became `null`.
- `serde_json` fails on a decimal, or an integer past 64 bits, in a `Value` or `NumberBuf` field, because it rounds the number before `jstrict` sees it. 0.16 took the rounded number. Read such a type with `jstrict::from_str` or `from_slice`, and write it with `jstrict::to_string`.

The compiler finds the rest.

- The features are `std`, which is on by default, and `serde`. Remove `canonicalize`, `contextual`, `serde_json`, `simdutf8` and `sonic-rs` from your manifest. Canonical output and SIMD are always there.
- There's no lenient mode. An escape for half of a surrogate pair is always an error, and the two halves have to be next to each other. 0.16 also read `"\uD800\n\uDC00"` and joined them.
- `to_i64` and the other integer methods look at the value of a number and not at its spelling, so `1e3` is 1000. `as_i64` returned `None` for it.
- Canonical output is a text, and the value stays as it is. A duplicate key and a number past the range of a double are errors, where 0.16 kept the duplicates and wrote another number.
- `Value` has no order, so it can't be a key of a `BTreeMap`. It works as a key of a `HashMap`.
- `Debug` prints the JSON, as in `{"a":[1]}`.
- The minimum supported Rust version is 1.89.0, down from 1.96.0.

This reads a port in each version.

```rust
// 0.16
let (config, code_map) = Value::parse_str(text)?;
let port = config
    .as_object()
    .and_then(|object| object.get("port").next())
    .and_then(Value::as_number)
    .and_then(|number| number.as_u64());

// 1.0
let config = Document::parse(text)?;
let port: u16 = config.read_required("port")?;
```

The table has the other names that changed.

| 0.16 | 1.0 |
|---|---|
| `parse_str_value(text)?`, `parse_slice_value(bytes)?` | `Value::parse(text)?`, which takes text and bytes |
| `Value::parse_str(text)?` with a `CodeMap` | `Document::parse(text)?`, then `span()` and `location()` on a `ValueRef` |
| `compact_print()`, `pretty_print()` | `to_string()`, `format!("{value:#}")` |
| `print_with(options)` | `format(&Format::pretty().indent_tabs(1))` |
| `as_string()`, `as_boolean()` | `as_str()`, `as_bool()` |
| `into_object()`, `into_array()`, `into_string()` | `Object::try_from(value)?`, `Array::try_from(value)?`, `Str::try_from(value)?` |
| `object.get(key).next()` | `get_all(key).next()` for the first value, `get_last(key)` for the last one |
| `get_unique(key)?` | `get_optional(key)?`, or `get_required(key)?` if the key has to be there |
| `remove(key)`, which returned an iterator | `remove_all(key)`, which returns the last value |
| `remove_unique(key)?` | `remove_optional(key)?`, or `remove_required(key)?` if the key has to be there |
| `iter()` and `entries()` with an `Entry` | `iter()` with pairs of a key and a value |
| `insert(key, value)`, which returned an iterator | `insert(key, value)`, which returns the last value it replaced |
| `push_front(key, value)` | `insert_at(0, key, value)` |
| `get_mut_or_insert_with(key, make)` | `get_last_or_insert_with(key, make)` |
| `sort()` | `sort_keys()` |
| `contains_duplicate_keys()` | `duplicates().next().is_some()` |
| `traverse()` | `walk()`, which returns values and no keys |
| `as_i64()`, `as_u64()` | `to_i64()`, `to_u64()` |
| `as_f64_lossless()`, `as_f64_lossy()` | `to_f64()`, `to_f64_rounded()` |
| `value.canonicalize()` | `canonical::to_string(&value)?` |
| `a.as_unordered() == b.as_unordered()` | `a == b`, which ignores the spelling of numbers too |
| `TryFromJson` | `TryFrom<ValueRef<'_>>`, or `Deserialize` |
| `to_value(item)?`, `from_value(value)?` | `to_value(&item)?`, `from_value(&value)?` |
| `Value::from_serde_json(other)` | `Value::parse(other.to_string())?` |
| `value.into_serde_json()` | `serde_json::to_value(&value)?`, which drops duplicate keys |

### Changes

#### 🚀 Features

- add strict rfc 8259 json documents and values

#### 🧹 Chores

- init

<!-- generated by git-cliff -->
