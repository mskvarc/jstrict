# Changelog

## [1.2.0](https://github.com/mskvarc/jstrict/compare/v1.1.0...v1.2.0) - 2027-01-01

### Highlights

`jstrict` 1.2 is faster again. It also has what a program needs that keeps numbers as text, writes a deserializer of its own or stores JSON that it checked before. Nothing from 1.1 is gone and no signature changed. "Good to know" lists where you might notice a difference anyway.

**Faster**

- `jstrict` checks UTF-8 while it copies a text for the parser, and only the stretches that aren't ASCII. In 1.1, everything after the first byte that isn't ASCII went through a second pass.
- `from_str` takes a `&str` as the UTF-8 that it is and doesn't check it again.
- On x86-64, the parser counts 16 digits of a number at once, so nearly every number takes one step. A list of integers with 1 to 9 digits takes 0.7 to 0.8 times as long as with 1.1. The end of a string takes one comparison less.
- On AArch64 and in portable code, the test of 8 bytes for digits is shorter. On an M3 Max, lists of numbers take about 0.9 times as long.
- Building a `Value` takes fewer steps for each value, and a long string is copied into it without a function call.
- On the two machines of the benchmarks page, reading one of the two documents of its tables into a `Value` takes 8 to 10% less time than with 1.1. A check takes 4 to 9% less, and reading into a `Document` 1 to 8% less.

**Numbers as text**

- `Number::parse` checks the text of a number and borrows it. It allocates nothing, whatever the length of the number.
- `Number::parts` gives you the minus, the integer, the fraction and the exponent as they're written. With them you can fill a decimal type or limit the digits without a number grammar of your own.

**serde**

- `from_str_seed` and `from_slice_seed` read a text with a `DeserializeSeed`, for a type that needs to know something that isn't in the text. Like `from_str`, they build no document in between.
- `Error::or_at` adds a location to an error that has none, such as the error of a number that was written as a string. A deserializer of your own over a `ValueRef` can now have `jstrict::Error` as its error, with a location for each field.
- `Deserializer::is_json_newtype` tells such a deserializer which newtype structs to pass on as they are. Then a `Value`, a `NumberBuf` or a `RawValue` inside your type still gets its JSON unchanged.

**Raw values**

- `RawValue::from_str_unchecked` and `RawValue::from_string_unchecked` make a raw value of a text that was checked before, such as one from a database, and don't read it again. They're `unsafe`, because everything that takes a raw value relies on its text. A build with debug assertions checks the text and panics if it isn't one JSON value.
- `RawView` is no longer `#[non_exhaustive]`. JSON has six kinds of values, so a `match` on all six needs no `_`.

### Good to know

- A `match` on a `RawView` that names all six variants and still has the `_` arm that 1.1 asked for now gets the warning `unreachable_patterns`. Remove the arm. A build that turns warnings into errors stops until you do.
- A seed for `from_str_seed` or `from_slice_seed` has to be `Clone`, and every call clones it once. If the text has a fault or doesn't fit the type, the seed reads it a second time to find the location of the error. A seed that counts or records something then does it twice. For a seed that you can't clone, parse a `Document` and pass a `Deserializer` to the seed.
- The location that `or_at` adds is in `location` and in the message of the `Error`. The error inside, which `invalid_number`, `shape_error` and their like return, stays as it was. An error with an added location isn't equal to the same error without one.
- A few things got slower. Reading a text of nothing but `true`, `false` and `null` into a `Value` takes about 12% longer. On x86-64, checking a list of integers with four digits takes 2 to 4% longer.

### Changes

#### 🚀 Features

- **number:** borrow a number from its text
- make RawView exhaustive
- **serde:** read a text with a seed
- **serde:** add Deserializer::is_json_newtype
- give an error a location from outside
- **number:** take a number apart as written
- make a raw value without a check

#### ⚡ Performance

- **value:** copy a long text without a call
- **parse:** keep the builder in registers
- **serde:** read a str without a UTF-8 check
- **parse:** check UTF-8 in runs, inside the copy
- **scan:** test a word for digits in three steps
- **scan:** end a string by one signed compare
- **scan:** count digits 16 at a time on x86

#### 📚 Documentation

- **serde:** say that a seed is cloned each call
- update the tables and the SIMD page

#### 📦 Dependencies

- update the lockfiles

#### 👷 CI

- update taiki-e/install-action to 2.91.15

#### 🧪 Tests

- **scan:** keep Miri's AVX2 build to short texts
- **scan:** close two gaps of the UTF-8 copy
- **scan:** reach the long-run rule under Miri

#### 🧹 Chores

- set the version to 1.2.0

## [1.1.0](https://github.com/mskvarc/jstrict/compare/v1.0.0...v1.1.0) - 2026-12-29

### Highlights

`jstrict` 1.1 is faster, and it can read JSON without parsing all of it into a tree. Nothing from 1.0 is gone and no signature changed. Everything that 1.0 promises still holds, and "Good to know" lists where you might notice a difference anyway.

**Faster**

- A parsed `Value` lies in a few large pieces of memory, where each array, object and long string used to have an allocation of its own. So reading a `Value` takes far fewer allocations, and dropping it doesn't visit the values in it. A clone shares the memory until one of the two is changed.
- `from_str` and `from_slice` read your types straight from the text, without a document in between.
- The names of a struct's fields are checked and put in quotation marks when your program is compiled, so writing one copies them. A short string is copied in one block, whatever its length.
- A document that's written again is copied from its source wherever that's compact already, also around strings with an escape.
- The parser foresees how long each indentation is, so files made for people read faster. Strings with escapes, numbers and long strings take fewer steps too.
- `==` of two values, `RawValue` and large objects that you look into only once or twice are faster as well.
- On x86-64, `jstrict` uses AVX2 to read a text into a `Document`, a `Value` or a `RawValue` if the CPU has it. It checks that when your program runs, so you need no compiler flag and no feature.

**Reading without a tree**

- `Reader` goes through a text token by token. It keeps a copy of the text and the containers it's inside of, so its memory doesn't grow with the number of values. It takes the same texts as a parse and stops with the same errors. `read_raw` takes or skips a whole value.
- `RawValue::view` takes a text that's known to be JSON apart, one level at a time, and lends you its parts as raw values.
- `RawValue::is_equivalent` compares two texts by the values they stand for.
- `to_raw_value` writes a type once, and you can send the result as often as you like.

**Working with values**

- `pointer` and `pointer_mut` follow a JSON Pointer (RFC 6901). It's the way back from the paths that `path_in` and a walk give you.
- `merge_patch` applies a merge patch (RFC 7396). With `merge_patch_with` you decide what removes a member, for data in which `null` is a value like any other.
- `one_or_many` goes through the items of an array, or gives you the value itself, for formats that leave out the brackets around a single item.
- `ArrayRef` has `get`, `first` and `last`, `Object` has `values_mut`, and `sort_all_keys` sorts a value at every depth. A walk knows the key and the depth of its last value.

**Errors, numbers and signatures**

- `redacted` gives you the message of an error without a key, a number or any character of the input, for logs and for answers to strangers.
- `Rounded` in a field lets a number go through another format, such as YAML, and rounds it, because the type says so. `Deserializer::rounded` does the same for a type that takes any number.
- `canonical::write_to` writes the RFC 8785 form to a file or a hasher.

### Good to know

- If you refuse duplicate keys, a text that finds no memory for the search for duplicate keys is always an error of the kind `InputTooLarge`. If the text also had a fault, 1.0 could give that fault, although a duplicate key stood in front of it.
- The parts of a parsed `Value` share its memory. If you take a small part out of a large value, it's copied, so it doesn't keep the rest in memory. A larger part can keep all of it. Because of these copies, taking a large value apart down to its last items is slower than in 1.0.
- A parsed `Value` can take more memory than in 1.0, most of all for a small text. `jstrict` guesses from the start of the text how much it needs. The `Document` of a large text takes less. If your program keeps many small values, look at what it uses before you deploy.
- Parsing a `Value` takes about 8 KB of the stack, a few more than in 1.0, so that a short text needs fewer allocations. In a build without optimization it takes about 65 KB. Neither grows with the depth or the length of the text. Check this if you parse in a thread with a small stack or on a microcontroller.
- An object of a `Document` with 128 members or more gets its index at the third lookup and no longer when it's parsed. If you look for three keys or more in such an object once and drop the document, that takes longer than in 1.0.
- An object of a `Value` with 48 members or more also gets its index later, at the second or third lookup.
- `size_hint` is `None` for the lists and maps that `from_str` and `from_slice` read, because nobody has counted them yet. `from_value` still knows the number.
- If the text has a fault or doesn't fit the type, `from_str` and `from_slice` read it into the type a second time to find the location of the error. A `Deserialize` impl with an effect of its own, such as a counter or a log line, sees both.
- A few things got slower. Reading a long list of short integers into a `Document` takes longer, and so does checking it as a `RawValue`. On a Core i5-8250U, that's also true of checking nested arrays, of the canonical form, and of the indented text of a long list of objects.

### Changes

#### 🚀 Features

- **serde:** add `Deserializer::rounded`
- **serde:** write a type into a raw value
- **canonical:** write to a file or a hasher
- **serde:** add `Rounded` for other formats
- read a text token by token
- look into a raw value without parsing it
- add JSON Pointer, merge patch and redaction

#### 🐛 Bug Fixes

- guess memory on 32-bit without overflow

#### ⚡ Performance

- find the kind of a value in one comparison
- **number:** round short numbers in fewer steps
- **serde:** check field names at compile time
- write short strings of a value in one block
- hash a value on its own storage
- **number:** read long fractions with one load
- **write:** copy compact JSON around escapes
- pass a reference to a value in two registers
- go through a document in half of the steps
- **parse:** inline the builder of a value
- **number:** find the end 8 digits at a time
- **parse:** skip indentation in one go
- **scan:** speed up strings of 17 to 80 bytes
- **parse:** read valid texts in one function
- keep a parsed value in one block of memory
- **serde:** read types without a document
- step over raw value parts 64 bytes at a time
- **parse:** read strings and escapes faster
- **document:** copy less while reading long texts
- **document:** index large objects lazily
- **number:** convert short numbers without a loop
- **parse:** use AVX2 where the CPU has it
- compare two values in fewer steps

#### 🔧 Refactor

- give error messages their own files

#### 📚 Documentation

- limit commit messages to 50/72
- rewrite the readme and examples, add docs/

#### 📦 Dependencies

- update all dependencies

#### 👷 CI

- run the tests and Miri faster with nextest
- run only the kernels under Miri with AVX2

#### 🧪 Tests

- import AVX2 only where std is used
- read floats past the range after other text
- check the output of new types and messages
- cover random pointers and the new types

#### 🧹 Chores

- set the version to 1.1.0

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
