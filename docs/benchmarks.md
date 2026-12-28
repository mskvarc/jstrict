# Benchmarks

These are the times that `jstrict` and other libraries take to read, write and compare JSON. They are nanoseconds per document, unless a column or a row says otherwise, and lower is better. The lowest time in each column is bold, together with every time within 5% of it.

**Results** · [Read](#read) · [Check](#check) · [Look up a few fields](#look-up-a-few-fields) · [Write](#write) · [Compare](#compare) · [Canonical output](#canonical-output) · [Documents that I never tuned for](#documents-that-i-never-tuned-for) · [Where other libraries are faster](#where-other-libraries-are-faster) · [Older x86 CPUs](#older-x86-cpus)\
**Method** · [Inputs](#inputs) · [Computers](#computers) · [How I measured](#how-i-measured) · [Libraries](#libraries) · [Run it yourself](#run-it-yourself)

## In short

Among the Rust crates, `jstrict` has the lowest time in almost every table, or one within 5% of it. The main exception is looking up a few fields, where `sonic-rs` can stop early. In C and C++, simdjson or yyjson is often faster at reading a text and using every value. For filling your own types, that is often simdjson or glaze, and for writing them glaze. [These cases](#where-other-libraries-are-faster) have their own section.

All of these libraries are quick. The slowest one here reads a thousand sensor documents in about 12&nbsp;ms, so the difference matters only if you process a lot of JSON.

## Inputs

| Input | What it is |
|---|---|
| Tweets<br>632&nbsp;kB | `twitter.json`, the answer of a web API, with indentation |
| Sensor<br>1.3&nbsp;kB | The measurements of an air-quality sensor, in one line |

`twitter.json` comes from the [examples of simdjson](https://github.com/simdjson/simdjson-data), and many JSON benchmarks use it. The sensor documents are generated. There are 150 of them, and they have different names, places and values.

A few tables name other files. The map is `canada.json` with 111,000 decimals, the poems are `poet.json` in Chinese, and the papers are `semanticscholar-corpus.json`. They are also from the examples of simdjson or from the [benchmark of yyjson](https://github.com/ibireme/yyjson_benchmark). The documents of 1 byte, 20 bytes and 1&nbsp;MB are generated, and so is a list of short strings with one escape in each.

## Computers

The tables show an Intel Core i9-9980HK. It does nothing but benchmarks, and its clock is fixed at 2.4&nbsp;GHz. That keeps the times steady, but they are longer than in normal use.

Below each table you can open the same one for an Apple M3 Max. Compare the libraries with each other and not the two CPUs.

## Read

`jstrict` keeps a number as text and converts it when you ask for it. The other libraries convert it while they read, except where their documentation offers something else. So the second table is the one to look at if your program uses the numbers.

### Into a tree

`Document::parse(text)`

<!-- table: times read twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **433** | **1,342** |
| simdjson (C++) | **437** | 1,883 |
| yyjson (C) | 518 | 1,634 |
| `simd-json` | 804 | 3,246 |
| sonic-cpp (C++) | 814 | 3,786 |
| `jiter` | 1,447 | 5,533 |
| `sonic-rs` | 1,544 | 2,552 |
| Boost.JSON (C++) | 1,792 | 5,637 |
| RapidJSON (C++) | 2,179 | 6,534 |
| `serde_json_borrow` | 2,592 | 7,516 |
| glaze (C++) | 2,850 | 8,623 |
| `serde_json` | 4,262 | 10,820 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **148** | **483** |
| simdjson (C++) | **154** | 718 |
| yyjson (C) | 162 | 567 |
| `simd-json` | 240 | 988 |
| `sonic-rs` | 281 | 795 |
| sonic-cpp (C++) | 301 | 1,251 |
| `jiter` | 448 | 1,954 |
| RapidJSON (C++) | 534 | 2,176 |
| `serde_json_borrow` | 621 | 2,241 |
| Boost.JSON (C++) | 748 | 2,238 |
| glaze (C++) | 795 | 3,095 |
| `serde_json` | 1,449 | 4,104 |

</details>

<!-- /table -->

### Into a tree, and use every value

This reads the text, converts every number and looks at every string and key.

<!-- table: times read_use twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson (C++) | **574** | 2,655 |
| **`jstrict`** | 642 | 2,887 |
| yyjson (C) | 662 | **2,400** |
| `simd-json` | 922 | 3,929 |
| sonic-cpp (C++) | 926 | 4,306 |
| `jiter` | 1,568 | 6,044 |
| `sonic-rs` | 1,864 | 4,331 |
| Boost.JSON (C++) | 1,909 | 6,163 |
| RapidJSON (C++) | 2,305 | 7,173 |
| `serde_json_borrow` | 2,689 | 7,982 |
| glaze (C++) | 2,948 | 9,108 |
| `serde_json` | 4,432 | 11,640 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| yyjson (C) | **206** | **820** |
| **`jstrict`** | **207** | 934 |
| simdjson (C++) | **210** | 954 |
| `simd-json` | 283 | 1,235 |
| sonic-cpp (C++) | 343 | 1,400 |
| `sonic-rs` | 391 | 1,480 |
| `jiter` | 509 | 2,201 |
| RapidJSON (C++) | 578 | 2,340 |
| `serde_json_borrow` | 661 | 2,403 |
| Boost.JSON (C++) | 786 | 2,500 |
| glaze (C++) | 830 | 3,311 |
| `serde_json` | 1,495 | 4,431 |

</details>

<!-- /table -->

### Into a tree that you can change

`Value::parse(text)`

<!-- table: times read_change twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **592** | **2,462** |
| yyjson (C) | 755 | 2,677 |
| sonic-cpp (C++) | 814 | 3,786 |
| `sonic-rs` | 1,544 | **2,552** |
| `simd-json` | 1,596 | 6,032 |
| Boost.JSON (C++) | 1,792 | 5,637 |
| RapidJSON (C++) | 2,179 | 6,534 |
| glaze (C++) | 2,850 | 8,623 |
| `serde_json` | 4,262 | 10,820 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **208** | **792** |
| `sonic-rs` | 281 | **795** |
| sonic-cpp (C++) | 301 | 1,251 |
| yyjson (C) | 302 | 1,229 |
| `simd-json` | 492 | 1,908 |
| RapidJSON (C++) | 534 | 2,176 |
| Boost.JSON (C++) | 748 | 2,238 |
| glaze (C++) | 795 | 3,095 |
| `serde_json` | 1,449 | 4,104 |

</details>

<!-- /table -->

### Into your own type

`jstrict::from_str(text)`, with the `serde` feature

simdjson On-Demand and glaze don't look at everything in the text. They accept a mistake in a member that the type doesn't have.

<!-- table: times read_type twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson On-Demand (C++) | **712** | **2,828** |
| glaze (C++) | 958 | **2,750** |
| **`jstrict`** | 958 | 3,711 |
| `simd-json` | 1,177 | 5,084 |
| `sonic-rs` | 1,774 | 4,626 |
| `serde_json` | 2,306 | 6,720 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson On-Demand (C++) | **256** | 1,098 |
| glaze (C++) | **256** | **945** |
| **`jstrict`** | 322 | 1,512 |
| `sonic-rs` | 387 | 1,634 |
| `simd-json` | 388 | 1,838 |
| `serde_json` | 600 | 2,114 |

</details>

<!-- /table -->

## Check

`RawValue::parse(text)` checks that a text is JSON and builds nothing.

<!-- table: times check twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **373** | **1,024** |
| simdjson (C++) | 432 | 1,626 |
| `serde_json` | 768 | 2,307 |
| Boost.JSON (C++) | 833 | 2,020 |
| glaze (C++) | 1,131 | 2,555 |
| `sonic-rs` | 1,149 | 1,958 |
| RapidJSON (C++) | 1,886 | 5,013 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **135** | **434** |
| simdjson (C++) | 153 | 631 |
| glaze (C++) | 279 | 937 |
| `serde_json` | 312 | 1,244 |
| `sonic-rs` | 315 | 1,135 |
| Boost.JSON (C++) | 419 | 1,094 |
| RapidJSON (C++) | 441 | 1,601 |

</details>

<!-- /table -->

## Look up a few fields

This finds three or four fields in a text. Most libraries read the whole text first. The ones marked as lazy search for the field, and they can miss a mistake in the rest of the text.

<!-- table: times lookup twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| sonic-cpp (C++), lazy | **274** | 4,839 |
| simdjson On-Demand (C++), lazy | 386 | **751** |
| simdjson (C++) | 434 | 1,775 |
| **`jstrict`** | 438 | 1,850 |
| yyjson (C) | 523 | 1,775 |
| sonic-cpp (C++) | 817 | 4,426 |
| `sonic-rs` | 1,548 | 2,763 |
| `simd-json` | 1,607 | 6,084 |
| Boost.JSON (C++) | 1,799 | 5,760 |
| RapidJSON (C++) | 2,185 | 7,569 |
| `sonic-rs`, lazy | 2,866 | 1,076 |
| `serde_json` | 4,297 | 11,000 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| sonic-cpp (C++), lazy | **107** | 1,202 |
| simdjson On-Demand (C++), lazy | 145 | **335** |
| **`jstrict`** | 149 | 682 |
| simdjson (C++) | 157 | 669 |
| yyjson (C) | 165 | 626 |
| `sonic-rs` | 279 | 859 |
| sonic-cpp (C++) | 294 | 1,293 |
| `simd-json` | 491 | 1,952 |
| RapidJSON (C++) | 520 | 2,227 |
| Boost.JSON (C++) | 750 | 2,327 |
| `sonic-rs`, lazy | 800 | 464 |
| `serde_json` | 1,464 | 4,276 |

</details>

<!-- /table -->

## Write

### A value

`value.to_string()`

<!-- table: times write_value twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **272** | **1,238** |
| yyjson (C) | 331 | 1,603 |
| sonic-cpp (C++) | 372 | 2,831 |
| simdjson (C++) | 401 | 2,185 |
| `jiter` | 424 | 2,388 |
| `sonic-rs` | 569 | 3,529 |
| glaze (C++) | 641 | 2,957 |
| Boost.JSON (C++) | 658 | 3,754 |
| `serde_json_borrow` | 701 | 3,021 |
| `serde_json` | 894 | 3,645 |
| `simd-json` | 949 | 4,493 |
| RapidJSON (C++) | 959 | 5,093 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **80** | **377** |
| sonic-cpp (C++) | 95 | 800 |
| yyjson (C) | 100 | 508 |
| `jiter` | 109 | 638 |
| simdjson (C++) | 139 | 740 |
| `sonic-rs` | 170 | 1,100 |
| glaze (C++) | 211 | 1,065 |
| `serde_json_borrow` | 279 | 1,285 |
| `serde_json` | 299 | 1,410 |
| `simd-json` | 309 | 1,432 |
| Boost.JSON (C++) | 359 | 1,594 |
| RapidJSON (C++) | 462 | 2,457 |

</details>

<!-- /table -->

### A value with indentation

`format!("{value:#}")`

<!-- table: times write_indented twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **389** | **1,667** |
| yyjson (C) | 456 | 2,209 |
| `jiter` | 461 | 2,617 |
| simdjson (C++) | 644 | 3,267 |
| glaze (C++) | 718 | 3,387 |
| `sonic-rs` | 1,036 | 5,134 |
| `simd-json` | 1,144 | 5,292 |
| `serde_json_borrow` | 1,156 | 4,600 |
| RapidJSON (C++) | 1,295 | 6,434 |
| `serde_json` | 1,446 | 5,146 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **94** | **442** |
| `jiter` | 122 | 727 |
| yyjson (C) | 135 | 609 |
| simdjson (C++) | 211 | 1,201 |
| glaze (C++) | 248 | 1,226 |
| `simd-json` | 380 | 1,845 |
| `sonic-rs` | 398 | 1,780 |
| `serde_json_borrow` | 429 | 1,898 |
| `serde_json` | 456 | 2,028 |
| RapidJSON (C++) | 555 | 2,972 |

</details>

<!-- /table -->

### Your own type

`jstrict::to_string(&value)`, with the `serde` feature

<!-- table: times write_type twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| glaze (C++) | **226** | **1,565** |
| **`jstrict`** | 247 | 2,021 |
| `sonic-rs` | 317 | 2,750 |
| `serde_json` | 411 | 2,589 |
| `simd-json` | 450 | 3,880 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **74** | 697 |
| glaze (C++) | **75** | **587** |
| `sonic-rs` | 95 | 894 |
| `simd-json` | 160 | 1,351 |
| `serde_json` | 187 | 1,120 |

</details>

<!-- /table -->

## Compare

`==` of two equal values that were read separately

<!-- table: times equal twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **143** | **1,035** |
| `serde_json_borrow` | 188 | **1,050** |
| `jiter` | 198 | 1,237 |
| yyjson (C) | 316 | 1,351 |
| sonic-cpp (C++) | 442 | 1,358 |
| `serde_json` | 464 | 2,188 |
| RapidJSON (C++) | 560 | 1,941 |
| `simd-json` | 609 | 1,705 |
| `sonic-rs` | 3,172 | 6,025 |
| Boost.JSON (C++) | 4,001 | 9,255 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **48** | **322** |
| `serde_json_borrow` | 89 | 476 |
| `jiter` | 98 | 520 |
| yyjson (C) | 105 | 556 |
| `serde_json` | 123 | 644 |
| `simd-json` | 178 | 718 |
| RapidJSON (C++) | 197 | 717 |
| sonic-cpp (C++) | 212 | 728 |
| `sonic-rs` | 984 | 2,415 |
| Boost.JSON (C++) | 1,588 | 4,242 |

</details>

<!-- /table -->

## Canonical output

`canonical::to_string(&value)` writes the form of RFC 8785. The other row is the crate `serde_json_canonicalizer`, which takes a value of `serde_json`.

<!-- table: times canonical twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **2,062** | **7,748** |
| `serde_json` | 9,644 | 37,260 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **634** | **3,000** |
| `serde_json` | 3,695 | 15,960 |

</details>

<!-- /table -->

## Documents that I never tuned for

I used the documents above while I worked on the speed of `jstrict`, so they could favour it. These are the times for two documents that I didn't time until the end. MDN is a [table of browser support](https://github.com/mdn/browser-compat-data/blob/main/api/Element.json) with 429&nbsp;kB and indentation. npm is the [answer of the npm registry](https://registry.npmjs.org/express) for the package `express`, with 824&nbsp;kB in one line. The last column has the fastest other library.

<!-- table: next apart -->

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use MDN, µs | 427 | **379**<br>simdjson (C++) |
| Read and use npm, µs | **993** | 1,082<br>simdjson (C++) |
| Read MDN to change it, µs | **438** | 576<br>yyjson (C) |
| Read npm to change it, µs | 1,073 | **991**<br>`sonic-rs` |
| Check MDN, µs | **253** | 267<br>simdjson (C++) |
| Check npm, µs | **500** | 727<br>simdjson (C++) |
| Write MDN, µs | **202** | 233<br>yyjson (C) |
| Write npm, µs | **591** | 671<br>yyjson (C) |

<details>
<summary>On the Apple M3 Max</summary>

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use MDN, µs | **125** | 135<br>simdjson (C++) |
| Read and use npm, µs | **320** | 375<br>yyjson (C) |
| Read MDN to change it, µs | **127** | 172<br>`sonic-rs` |
| Read npm to change it, µs | **311** | **305**<br>`sonic-rs` |
| Check MDN, µs | **79** | 92<br>simdjson (C++) |
| Check npm, µs | **181** | 262<br>simdjson (C++) |
| Write MDN, µs | **51** | 57<br>yyjson (C) |
| Write npm, µs | **166** | 181<br>yyjson (C) |

</details>

<!-- /table -->

Comparing two values with `==` takes `jstrict` and `serde_json_borrow` the same time for MDN on the i9. In the other three cases, `jstrict` has the lowest time.

## Where other libraries are faster

I timed 1,348 pairs of an operation and an input, and generated most of the inputs to find weak spots. Another library was more than 5% faster in 556 of them on the i9 and in 498 on the M3 Max. About a third of the time, that was yyjson. In 273 and 225 of the pairs, one of the Rust crates was faster. These are the main cases.

<!-- table: lost faster -->

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use a sensor | 2,887 | **2,400**<br>yyjson (C) |
| Read and use the map, µs | 8,673 | **6,039**<br>yyjson (C) |
| Read and use 20 bytes | 224 | **134**<br>yyjson (C) |
| Read and use strings with an escape, µs | 34 | **12**<br>simdjson (C++) |
| Read the papers to change them, ms | 18 | **12**<br>`sonic-rs` |
| Read a sensor into a type | 3,711 | **2,750**<br>glaze (C++) |
| Check 1 byte | 44 | **20**<br>`serde_json` |
| Look up fields in a sensor | 1,850 | **751**<br>simdjson On-Demand (C++), lazy |
| Look up fields at the start of 1&nbsp;MB | 901,800 | **1,196**<br>`sonic-rs`, lazy |
| Write the poems, µs | 1,498 | **950**<br>yyjson (C) |
| Write a sensor from a type | 2,021 | **1,565**<br>glaze (C++) |
| Compare the map, µs | 1,635 | **940**<br>sonic-cpp (C++) |

<details>
<summary>On the Apple M3 Max</summary>

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use a sensor | 934 | **820**<br>yyjson (C) |
| Read and use the map, µs | 2,552 | **1,699**<br>yyjson (C) |
| Read and use 20 bytes | 76 | **53**<br>yyjson (C) |
| Read and use strings with an escape | 11,670 | **3,807**<br>simdjson (C++) |
| Read the papers to change them, µs | 4,658 | **3,184**<br>`sonic-rs` |
| Read a sensor into a type | 1,512 | **945**<br>glaze (C++) |
| Check 1 byte | 14 | **7.5**<br>glaze (C++) |
| Look up fields in a sensor | 682 | **335**<br>simdjson On-Demand (C++), lazy |
| Look up fields at the start of 1&nbsp;MB | 386,000 | **535**<br>`sonic-rs`, lazy |
| Write the poems, µs | 314 | **270**<br>yyjson (C) |
| Write a sensor from a type | 697 | **587**<br>glaze (C++) |
| Compare the map, µs | 369 | **326**<br>yyjson (C) |

</details>

<!-- /table -->

- Going through a tree takes longer in `jstrict`, and more so if it holds many numbers. It goes over the digits of a number twice, once while it reads and once when you ask for the value.
- A lazy reader stops at the field that you want. `jstrict` checks the whole text first, so it also finds a mistake behind the field.
- `String` always allocates, and `std::string` in C++ doesn't for a short text. That matters when you read your own types with many short strings.

## Older x86 CPUs

`jstrict` picks the instructions when your program runs. It uses AVX2 to read a text into a `Document`, a `Value` or a `RawValue`. The table shows the times on the i9 with AVX2 and with only SSE2. For these two documents, AVX2 gains 4% at most. Writing always uses SSE2. So does reading your own types, except where `jstrict` steps over [a whole value](simd.md#instruction-sets).

<!-- table: own levels -->

|  | AVX2 | SSE2 |
|---|--:|--:|
| Read the tweets, µs | 433 | 450 |
| Read a sensor | 1,342 | 1,385 |
| Read the tweets to change them, µs | 592 | 610 |
| Read a sensor to change it | 2,462 | 2,450 |
| Check the tweets, µs | 373 | 370 |
| Check a sensor | 1,024 | 1,031 |

<!-- /table -->

## How I measured

- Every library does the same work. Before the measurement, I compared the values that each library read with those of `jstrict`. An input that a library refuses is left out for that library.
- For each library I timed the fastest call that its documentation offers for the job. `simd-json` has three kinds of trees, for example, and the tables show the one with the lowest time.
- RapidJSON and sonic-cpp don't check whether a text is UTF-8. I left them in the tables, because that is how people use them.
- All libraries allocate with jemalloc 5.4.0, also those in C and C++.
- Rust code is built with Rust 1.100.1 in release mode, with thin LTO and one codegen unit. C and C++ code is built with clang and `-O3`, in version 23.1.8 on the i9 and Apple's 21.0.0 on the M3 Max. On the i9, sonic-cpp is built with gcc 16.2.1.
- No build is for a specific CPU. `sonic-rs` picks its instructions when it is compiled, so it doesn't use AVX2 on the i9. It would with `-C target-cpu=x86-64-v3`.
- For the documents in the tables of each task, and for MDN and npm, a time is the median of at least twelve runs. For all other inputs, it is the median of three, except for two texts of 64&nbsp;MB that ran once on the i9. In a run, all libraries take turns seven times, with the documents in a new order each time.
- I compared one half of the twelve runs with the other. Nine of ten times differ by less than 1.1% on the i9 and by less than 3.5% on the M3 Max. I treat differences below 5% as a tie.
- On the i9, a time also depends on where the compiler puts a jump. I made a second build with the jumps in other places, and nine of ten times were within 15% of those of the first one. There, another library was more than 5% faster in 556 of 1,342 pairs.
- I haven't timed libraries for other languages, such as `sonic` for Go.

## Libraries

I measured `jstrict` 1.1.0 on 29 December 2026 against these versions.

| Library | What it is |
|---|---|
| [`serde_json`](https://crates.io/crates/serde_json) 1.0.157 | JSON with Serde |
| [`sonic-rs`](https://crates.io/crates/sonic-rs) 0.5.12 | JSON with Serde and SIMD |
| [`simd-json`](https://crates.io/crates/simd-json) 0.19.0 | A port of simdjson |
| [`jiter`](https://crates.io/crates/jiter) 0.21.0 | The JSON parser of Pydantic |
| [`serde_json_borrow`](https://crates.io/crates/serde_json_borrow) 0.9.0 | A tree that borrows its strings |
| [`serde_json_canonicalizer`](https://crates.io/crates/serde_json_canonicalizer) 0.4.1 | Canonical output |
| [simdjson](https://github.com/simdjson/simdjson) 5.6.0 | A JSON parser for C++ with SIMD |
| [yyjson](https://github.com/ibireme/yyjson) 0.13.0 | A JSON library for C |
| [RapidJSON](https://github.com/Tencent/rapidjson) at 297637b | A JSON library for C++ |
| [sonic-cpp](https://github.com/bytedance/sonic-cpp) 1.0.2 | A JSON library for C++ with SIMD |
| [glaze](https://github.com/stephenberry/glaze) 9.1.0 | JSON for the types of C++ |
| [Boost.JSON](https://github.com/boostorg/json) 1.92 | A JSON library for C++ |

## Run it yourself

```sh
cargo bench --package jstrict-benches
```

This compares `jstrict` with `serde_json`, `sonic-rs` and `simd-json` on generated documents. Criterion shows the time for a whole set of documents and not for one, so compare the rows with each other.

The tables come from a larger program that also has the C and C++ libraries. It isn't published yet.
