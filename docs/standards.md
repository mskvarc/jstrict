# How `jstrict` follows its standards

This page shows what `jstrict` does with unusual input, and which part of a standard it follows there. It is for people who need the same result as another program, or who wonder why a text was refused. The [overview](../README.md#standards) lists what `jstrict` covers of each standard.

**Standards** · [JSON texts](#json-texts) · [Equality](#equality) · [Floats](#floats) · [Canonical output](#canonical-output) · [JSON Pointer](#json-pointer) · [Merge patches](#merge-patches)\
**Compare** · [Where other parsers differ](#where-other-parsers-differ)

## JSON texts

[RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) defines the grammar. ECMA-404 has the same one.

| Input | Result |
|---|---|
| `7` | Accepted, because any value can be a text ([§&nbsp;2](https://www.rfc-editor.org/rfc/rfc8259#section-2)) |
| `[1,]` | Refused, because a value has to follow a comma ([§&nbsp;5](https://www.rfc-editor.org/rfc/rfc8259#section-5)) |
| `[1] // x` | Refused, because JSON has no comments ([§&nbsp;2](https://www.rfc-editor.org/rfc/rfc8259#section-2)) |
| `1 2` | Refused, because a text is one value ([§&nbsp;2](https://www.rfc-editor.org/rfc/rfc8259#section-2)) |
| `01`, `+1`, `1.` | Refused ([§&nbsp;6](https://www.rfc-editor.org/rfc/rfc8259#section-6)) |
| `NaN` | Refused ([§&nbsp;6](https://www.rfc-editor.org/rfc/rfc8259#section-6)) |
| `1e400` | Accepted, and kept as it is written ([§&nbsp;6](https://www.rfc-editor.org/rfc/rfc8259#section-6)) |
| A tab in a string | Refused, because it has to be escaped ([§&nbsp;7](https://www.rfc-editor.org/rfc/rfc8259#section-7)) |
| `"\ud834\udd1e"` | Read as the one character `𝄞` ([§&nbsp;7](https://www.rfc-editor.org/rfc/rfc8259#section-7)) |
| `"\ud800"` | Refused, although the grammar allows it ([§&nbsp;9](https://www.rfc-editor.org/rfc/rfc8259#section-9)) |
| A byte order mark at the start | Refused ([§&nbsp;8.1](https://www.rfc-editor.org/rfc/rfc8259#section-8.1)) |
| The byte `FF` | Refused, because it isn't UTF-8 ([§&nbsp;8.1](https://www.rfc-editor.org/rfc/rfc8259#section-8.1)) |

The RFC leaves these points to the parser.

- An escape for half of a surrogate pair, such as `\ud800`, isn't a character, and a Rust string can't hold it. [Section 8.2](https://www.rfc-editor.org/rfc/rfc8259#section-8.2) calls the behaviour of parsers there unpredictable, and [section 9](https://www.rfc-editor.org/rfc/rfc8259#section-9) allows limits on the characters of a string. `jstrict` refuses the text. The two halves have to be next to each other and in the right order.
- [Section 8.1](https://www.rfc-editor.org/rfc/rfc8259#section-8.1) allows a parser to ignore a byte order mark at the start. `jstrict` doesn't, so remove it before you parse.
- The RFC says that keys [should be unique](https://www.rfc-editor.org/rfc/rfc8259#section-4), but not that they must be. By default, `jstrict` keeps every member with a duplicate key. `ParseOptions::reject_duplicate_keys` refuses them, and it also finds the duplicate in `{"a":1,"\u0061":2}`.
- [Section 9](https://www.rfc-editor.org/rfc/rfc8259#section-9) allows limits. `jstrict` refuses a text of 4&nbsp;GiB or more, and types that you read through serde can be nested 128 levels deep. There is no other limit by default. `max_depth(2)` accepts `[[1]]` and refuses `[[[1]]]`. `max_values(3)` accepts `[1,2]` and refuses `[1,2,3]`, because the array counts too.
- Strings aren't normalised. An `é` that is one character and an `e` with a combining accent stay two different strings.

A `Value` keeps the spelling of a number, but not the escapes of a string or the whitespace. A `Document` keeps the whole text.

## Equality

`==` follows [section 4.6 of RFC 6902](https://www.rfc-editor.org/rfc/rfc6902#section-4.6), and [section 4.2.2 of JSON Schema](https://json-schema.org/draft/2020-12/json-schema-core#section-4.2.2) has the same rules. `is_identical` also compares the order of members and the spelling of numbers.

| Values | `==` |
|---|---|
| `1`, `1.0` | Equal, because the numbers have the same value |
| `0`, `-0` | Equal |
| `10e399`, `1e400` | Equal, although neither fits a double |
| `0.1`, `0.10000000000000000001` | Different, because every digit counts |
| `{"a":1,"b":2}`, `{"b":2,"a":1}` | Equal, because the order of members doesn't count |
| `[1,2]`, `[2,1]` | Different |
| `"\u00e9"`, `"é"` | Equal, because the characters are the same |

- With duplicate keys, `jstrict` pairs the members one to one, in any order. So `{"a":1,"a":2}` equals `{"a":2,"a":1}`, and `{"a":1,"a":1}` doesn't equal `{"a":1,"a":2}`.
- That differs from the RFC. By its letter, `{"a":1,"a":1}` would equal `{"a":1,"a":2}`, but not the other way round. Rust's `Eq` doesn't allow that.
- Equal values have equal hashes, so you can use them as keys of a map.

## Floats

An `f64` is written as JavaScript writes it, by the rules of [`Number::toString` in ECMA-262](https://tc39.es/ecma262/#sec-numeric-types-number-tostring). That takes the fewest digits that give the same float again. An `f32` is written by the same rules, with the fewest digits that give the same `f32` again. So `0.1_f32` is written as `0.1`.

| Float | Text |
|---|---|
| `1.0` | `1` |
| `1e16` | `10000000000000000` |
| `1e21` | `1e+21` |
| `0.000001` | `0.000001` |
| `0.0000001` | `1e-7` |
| `-0.0` | `-0`, where JavaScript writes `0` and loses the sign |
| NaN, infinity | An error, because JSON has no number for them |

A number that comes from a text keeps its own spelling, except in canonical output.

## Canonical output

[RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) gives the same JSON the same text, however it was spelled. The functions in `canonical` write it.

| Input | Result |
|---|---|
| `{"b":1.0,"a":2}` | `{"a":2,"b":1}` ([§&nbsp;3.2.2.3](https://www.rfc-editor.org/rfc/rfc8785#section-3.2.2.3) and [§&nbsp;3.2.3](https://www.rfc-editor.org/rfc/rfc8785#section-3.2.3)) |
| `-0` | `0` ([appendix&nbsp;B](https://www.rfc-editor.org/rfc/rfc8785#appendix-B)) |
| `9007199254740993` | Ends in `992`, because every number is written as a double ([§&nbsp;3.2.2.3](https://www.rfc-editor.org/rfc/rfc8785#section-3.2.2.3)) |
| `1e400` | An error, because no double is that large ([§&nbsp;3.1](https://www.rfc-editor.org/rfc/rfc8785#section-3.1)) |
| `{"a":1,"a":1}` | An error, because keys have to be unique ([§&nbsp;3.1](https://www.rfc-editor.org/rfc/rfc8785#section-3.1)) |

- Members are sorted by the UTF-16 code units of their keys, so U+1D11E comes before U+FB33. `sort_keys` sorts by code points, where it is the other way round.
- The RFC expects numbers that [fit a double](https://www.rfc-editor.org/rfc/rfc8785#section-3.1), and its own example rounds a longer one. `jstrict` rounds too and doesn't return an error. To find such numbers first, look for one whose `to_f64` returns `None`.

## JSON Pointer

[RFC 6901](https://www.rfc-editor.org/rfc/rfc6901) describes where a value is, as in `/list/0`. `pointer` looks up the value. `path_in` of a location and `path` of a walk return such a pointer.

| Pointer | Result |
|---|---|
| An empty text | The whole value ([§&nbsp;5](https://www.rfc-editor.org/rfc/rfc6901#section-5)) |
| `/` | The member with the empty key ([§&nbsp;5](https://www.rfc-editor.org/rfc/rfc6901#section-5)) |
| `/a~1b` | The member with the key `a/b` ([§&nbsp;4](https://www.rfc-editor.org/rfc/rfc6901#section-4)) |
| `/m~0n` | The member with the key `m~n` ([§&nbsp;4](https://www.rfc-editor.org/rfc/rfc6901#section-4)) |
| `/list/01` | An error, because an index has no leading zero ([§&nbsp;4](https://www.rfc-editor.org/rfc/rfc6901#section-4)) |
| `/list/-` | An error, because this item comes after the last one ([§&nbsp;4](https://www.rfc-editor.org/rfc/rfc6901#section-4)) |
| `list` | An error, because a pointer that isn't empty starts with `/` ([§&nbsp;3](https://www.rfc-editor.org/rfc/rfc6901#section-3)) |
| `/a~2b` | An error, because only `~0` and `~1` are escapes ([§&nbsp;3](https://www.rfc-editor.org/rfc/rfc6901#section-3)) |

If several members have the key, `pointer` returns an error, as [section 4](https://www.rfc-editor.org/rfc/rfc6901#section-4) says. If you have a pointer from the fragment of a URL, such as `#/a%20b`, remove the `#` and decode the percent escapes before you pass it.

## Merge patches

[RFC 7396](https://www.rfc-editor.org/rfc/rfc7396) describes changes to JSON. A merge patch has only the members that change. `merge_patch` applies one, with the results that [appendix A](https://www.rfc-editor.org/rfc/rfc7396#appendix-A) lists.

| Value and patch | Result |
|---|---|
| `{"a":"b"}`<br>`{"a":null}` | `{}`, because `null` removes a member |
| `{"a":[1,2]}`<br>`{"a":[1,null]}` | `{"a":[1,null]}`, because an array is replaced as a whole |
| `[1,2]`<br>`{"a":"b","c":null}` | `{"a":"b"}` |
| `{"a":"b"}`<br>`["c"]` | `["c"]` |
| `{}`<br>`{"a":{"b":{"c":null}}}` | `{"a":{"b":{}}}` |

- A patch can't set a member to `null`. If your data needs that, `merge_patch_with` lets you choose what removes a member.
- [Section 2](https://www.rfc-editor.org/rfc/rfc7396#section-2) doesn't ask for the order of members to be kept. In `jstrict`, a member that was there keeps its place, and new ones follow at the end.
- The same section leaves the result for duplicate keys undefined. In `jstrict`, a patch changes the last member with the key or removes all of them. If the patch itself has a duplicate key, its members are applied one after the other.

## Where other parsers differ

This is what other parsers do with the same texts. For the Rust crates, there is also a [comparison](../README.md#comparison) in the overview.

| Input | Results |
|---|---|
| `{"a":1,"a":2}` | `jstrict` keeps both members. Python 3.15.3, Node.js 26.15.1, Go 1.27.5, Ruby 4.0.10 and jq 1.8.2 keep the last one |
| `"\ud800"` | `jstrict`, Ruby and jq refuse it. Python and Node.js keep the lone surrogate, and Go replaces it with U+FFFD |
| `NaN` | `jstrict`, Node.js, Go and Ruby refuse it. Python reads it as a float, and jq as `null` |
| `1e400` | `jstrict` and jq keep its value. Go returns an error, and Python, Node.js and Ruby read infinity |
| A 30-digit integer | `jstrict`, Python, Ruby and jq keep it. Node.js and Go round it to a double |
| `0.10000000000000000001` | `jstrict` and jq keep it. The other four read `0.1` |
| A byte order mark at the start | jq ignores it, and so does Python if the text comes as bytes. `jstrict` and the other three refuse it |
| `[1] // x` | Ruby accepts the comment. `jstrict` and the other four refuse it |
| `[01]` | jq reads `[1]`. `jstrict` and the other four refuse it |
