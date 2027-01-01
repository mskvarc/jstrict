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
| **`jstrict`** | **419** | **1,323** |
| simdjson (C++) | **440** | 1,888 |
| yyjson (C) | 543 | 1,559 |
| `simd-json` | 802 | 3,255 |
| sonic-cpp (C++) | 815 | 3,799 |
| `jiter` | 1,474 | 5,388 |
| `sonic-rs` | 1,534 | 2,627 |
| Boost.JSON (C++) | 1,805 | 5,739 |
| RapidJSON (C++) | 2,148 | 6,555 |
| `serde_json_borrow` | 2,586 | 7,128 |
| glaze (C++) | 2,967 | 8,779 |
| `serde_json` | 4,267 | 10,720 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **137** | **454** |
| simdjson (C++) | 148 | 700 |
| yyjson (C) | 157 | 601 |
| `simd-json` | 229 | 958 |
| `sonic-rs` | 273 | 784 |
| sonic-cpp (C++) | 288 | 1,238 |
| `jiter` | 426 | 1,934 |
| RapidJSON (C++) | 529 | 2,128 |
| `serde_json_borrow` | 588 | 2,182 |
| Boost.JSON (C++) | 720 | 2,163 |
| glaze (C++) | 758 | 3,032 |
| `serde_json` | 1,391 | 4,025 |

</details>

<!-- /table -->

### Into a tree, and use every value

This reads the text, converts every number and looks at every string and key.

<!-- table: times read_use twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson (C++) | **586** | 2,690 |
| **`jstrict`** | 633 | 2,841 |
| yyjson (C) | 693 | **2,298** |
| `simd-json` | 918 | 3,893 |
| sonic-cpp (C++) | 924 | 4,305 |
| `jiter` | 1,587 | 5,925 |
| `sonic-rs` | 1,855 | 4,429 |
| Boost.JSON (C++) | 1,915 | 6,270 |
| RapidJSON (C++) | 2,278 | 7,576 |
| `serde_json_borrow` | 2,687 | 7,831 |
| glaze (C++) | 3,069 | 9,272 |
| `serde_json` | 4,430 | 11,520 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **199** | **872** |
| simdjson (C++) | **202** | 918 |
| yyjson (C) | **204** | **831** |
| `simd-json` | 285 | 1,180 |
| sonic-cpp (C++) | 338 | 1,358 |
| `sonic-rs` | 378 | 1,417 |
| `jiter` | 495 | 2,153 |
| RapidJSON (C++) | 581 | 2,257 |
| `serde_json_borrow` | 647 | 2,437 |
| Boost.JSON (C++) | 776 | 2,366 |
| glaze (C++) | 822 | 3,217 |
| `serde_json` | 1,472 | 4,291 |

</details>

<!-- /table -->

### Into a tree that you can change

`Value::parse(text)`

<!-- table: times read_change twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **531** | **2,260** |
| yyjson (C) | 776 | 2,547 |
| sonic-cpp (C++) | 815 | 3,799 |
| `sonic-rs` | 1,534 | 2,627 |
| `simd-json` | 1,591 | 6,027 |
| Boost.JSON (C++) | 1,805 | 5,739 |
| RapidJSON (C++) | 2,148 | 6,555 |
| glaze (C++) | 2,967 | 8,779 |
| `serde_json` | 4,267 | 10,720 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **187** | **716** |
| `sonic-rs` | 273 | 784 |
| sonic-cpp (C++) | 288 | 1,238 |
| yyjson (C) | 289 | 1,227 |
| `simd-json` | 468 | 1,875 |
| RapidJSON (C++) | 529 | 2,128 |
| Boost.JSON (C++) | 720 | 2,163 |
| glaze (C++) | 758 | 3,032 |
| `serde_json` | 1,391 | 4,025 |

</details>

<!-- /table -->

### Into your own type

`jstrict::from_str(text)`, with the `serde` feature

simdjson On-Demand and glaze don't look at everything in the text. They accept a mistake in a member that the type doesn't have.

<!-- table: times read_type twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson On-Demand (C++) | **705** | **2,833** |
| **`jstrict`** | 913 | 3,732 |
| glaze (C++) | 1,118 | **2,772** |
| `simd-json` | 1,179 | 5,018 |
| `sonic-rs` | 1,751 | 4,590 |
| `serde_json` | 2,309 | 6,527 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| simdjson On-Demand (C++) | **247** | 1,040 |
| glaze (C++) | **249** | **910** |
| **`jstrict`** | 307 | 1,466 |
| `simd-json` | 372 | 1,746 |
| `sonic-rs` | 376 | 1,604 |
| `serde_json` | 541 | 2,044 |

</details>

<!-- /table -->

## Check

`RawValue::parse(text)` checks that a text is JSON and builds nothing.

<!-- table: times check twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **346** | **948** |
| simdjson (C++) | 434 | 1,666 |
| `serde_json` | 788 | 2,418 |
| Boost.JSON (C++) | 850 | 2,213 |
| glaze (C++) | 1,101 | 2,546 |
| `sonic-rs` | 1,166 | 1,985 |
| RapidJSON (C++) | 1,863 | 4,969 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **130** | **397** |
| simdjson (C++) | 148 | 599 |
| glaze (C++) | 283 | 1,006 |
| `serde_json` | 302 | 1,197 |
| `sonic-rs` | 308 | 1,095 |
| Boost.JSON (C++) | 417 | 1,057 |
| RapidJSON (C++) | 428 | 1,556 |

</details>

<!-- /table -->

## Look up a few fields

This finds three or four fields in a text. Most libraries read the whole text first. The ones marked as lazy search for the field, and they can miss a mistake in the rest of the text.

<!-- table: times lookup twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| sonic-cpp (C++), lazy | **274** | 4,836 |
| simdjson On-Demand (C++), lazy | 378 | **748** |
| **`jstrict`** | 424 | 1,769 |
| simdjson (C++) | 436 | 1,808 |
| yyjson (C) | 547 | 1,684 |
| sonic-cpp (C++) | 818 | 4,435 |
| `sonic-rs` | 1,540 | 2,841 |
| `simd-json` | 1,603 | 6,048 |
| Boost.JSON (C++) | 1,809 | 5,871 |
| RapidJSON (C++) | 2,157 | 7,519 |
| `sonic-rs`, lazy | 2,914 | 1,066 |
| `serde_json` | 4,294 | 10,910 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| sonic-cpp (C++), lazy | **105** | 1,159 |
| simdjson On-Demand (C++), lazy | 128 | **313** |
| **`jstrict`** | 141 | 643 |
| simdjson (C++) | 150 | 647 |
| yyjson (C) | 159 | 608 |
| `sonic-rs` | 273 | 844 |
| sonic-cpp (C++) | 288 | 1,274 |
| `simd-json` | 474 | 1,893 |
| RapidJSON (C++) | 524 | 2,149 |
| Boost.JSON (C++) | 720 | 2,223 |
| `sonic-rs`, lazy | 780 | 453 |
| `serde_json` | 1,410 | 4,107 |

</details>

<!-- /table -->

## Write

### A value

`value.to_string()`

<!-- table: times write_value twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **267** | **1,195** |
| yyjson (C) | 365 | 1,678 |
| sonic-cpp (C++) | 370 | 2,827 |
| simdjson (C++) | 408 | 2,219 |
| `jiter` | 419 | 2,470 |
| `sonic-rs` | 592 | 3,615 |
| glaze (C++) | 627 | 2,902 |
| `serde_json_borrow` | 655 | 3,009 |
| `serde_json` | 812 | 3,616 |
| Boost.JSON (C++) | 892 | 4,636 |
| `simd-json` | 962 | 4,512 |
| RapidJSON (C++) | 1,106 | 5,699 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **77** | **363** |
| yyjson (C) | 90 | 444 |
| sonic-cpp (C++) | 93 | 767 |
| `jiter` | 105 | 612 |
| simdjson (C++) | 134 | 714 |
| `sonic-rs` | 166 | 1,067 |
| glaze (C++) | 208 | 1,091 |
| `serde_json_borrow` | 268 | 1,230 |
| `serde_json` | 288 | 1,338 |
| `simd-json` | 295 | 1,375 |
| Boost.JSON (C++) | 351 | 1,546 |
| RapidJSON (C++) | 526 | 2,425 |

</details>

<!-- /table -->

### A value with indentation

`format!("{value:#}")`

<!-- table: times write_indented twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **392** | **1,586** |
| `jiter` | 476 | 2,644 |
| yyjson (C) | 503 | 2,374 |
| simdjson (C++) | 647 | 3,266 |
| glaze (C++) | 736 | 3,362 |
| `sonic-rs` | 1,098 | 5,223 |
| `serde_json_borrow` | 1,173 | 4,650 |
| `simd-json` | 1,174 | 5,308 |
| RapidJSON (C++) | 1,343 | 6,975 |
| `serde_json` | 1,472 | 5,193 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **95** | **423** |
| `jiter` | 120 | 698 |
| yyjson (C) | 130 | 589 |
| simdjson (C++) | 205 | 1,164 |
| glaze (C++) | 244 | 1,182 |
| `simd-json` | 377 | 1,781 |
| `sonic-rs` | 390 | 1,749 |
| `serde_json_borrow` | 418 | 1,832 |
| `serde_json` | 443 | 1,937 |
| RapidJSON (C++) | 603 | 2,990 |

</details>

<!-- /table -->

### Your own type

`jstrict::to_string(&value)`, with the `serde` feature

<!-- table: times write_type twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| glaze (C++) | **227** | **1,545** |
| **`jstrict`** | 244 | 2,011 |
| `sonic-rs` | 310 | 2,788 |
| `serde_json` | 392 | 2,587 |
| `simd-json` | 444 | 3,937 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **73** | 675 |
| glaze (C++) | **74** | **571** |
| `sonic-rs` | 99 | 887 |
| `simd-json` | 157 | 1,312 |
| `serde_json` | 182 | 1,080 |

</details>

<!-- /table -->

## Compare

`==` of two equal values that were read separately

<!-- table: times equal twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **144** | **1,093** |
| `serde_json_borrow` | 188 | **1,041** |
| `jiter` | 201 | 1,261 |
| yyjson (C) | 305 | 1,305 |
| sonic-cpp (C++) | 438 | 1,358 |
| `serde_json` | 466 | 2,161 |
| RapidJSON (C++) | 606 | 1,928 |
| `simd-json` | 613 | 1,703 |
| `sonic-rs` | 3,134 | 6,381 |
| Boost.JSON (C++) | 4,040 | 9,411 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **46** | **309** |
| `serde_json_borrow` | 87 | 457 |
| `jiter` | 94 | 496 |
| yyjson (C) | 103 | 534 |
| `serde_json` | 121 | 625 |
| `simd-json` | 166 | 699 |
| RapidJSON (C++) | 189 | 686 |
| sonic-cpp (C++) | 252 | 739 |
| `sonic-rs` | 943 | 2,313 |
| Boost.JSON (C++) | 1,513 | 4,055 |

</details>

<!-- /table -->

## Canonical output

`canonical::to_string(&value)` writes the form of RFC 8785. The other row is the crate `serde_json_canonicalizer`, which takes a value of `serde_json`.

<!-- table: times canonical twitter sensor -->

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **2,079** | **7,694** |
| `serde_json` | 9,705 | 37,450 |

<details>
<summary>On the Apple M3 Max</summary>

| Library | Tweets, µs | Sensor |
|---|--:|--:|
| **`jstrict`** | **609** | **2,933** |
| `serde_json` | 3,686 | 15,450 |

</details>

<!-- /table -->

## Documents that I never tuned for

I used the documents above while I worked on the speed of `jstrict`, so they could favour it. These are the times for two documents that I didn't time until the end. MDN is a [table of browser support](https://github.com/mdn/browser-compat-data/blob/main/api/Element.json) with 429&nbsp;kB and indentation. npm is the [answer of the npm registry](https://registry.npmjs.org/express) for the package `express`, with 824&nbsp;kB in one line. The last column has the fastest other library.

<!-- table: next apart -->

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use MDN, µs | 421 | **383**<br>simdjson (C++) |
| Read and use npm, µs | **994** | 1,081<br>yyjson (C) |
| Read MDN to change it, µs | **396** | 578<br>yyjson (C) |
| Read npm to change it, µs | **899** | 1,078<br>`sonic-rs` |
| Check MDN, µs | **230** | 268<br>simdjson (C++) |
| Check npm, µs | **476** | 732<br>simdjson (C++) |
| Write MDN, µs | **194** | 256<br>yyjson (C) |
| Write npm, µs | **579** | 726<br>yyjson (C) |

<details>
<summary>On the Apple M3 Max</summary>

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use MDN, µs | **118** | 130<br>simdjson (C++) |
| Read and use npm, µs | **319** | 374<br>simdjson (C++) |
| Read MDN to change it, µs | **118** | 171<br>`sonic-rs` |
| Read npm to change it, µs | **281** | 296<br>`sonic-rs` |
| Check MDN, µs | **75** | 90<br>simdjson (C++) |
| Check npm, µs | **173** | 242<br>simdjson (C++) |
| Write MDN, µs | **49** | 53<br>yyjson (C) |
| Write npm, µs | **163** | **165**<br>yyjson (C) |

</details>

<!-- /table -->

Comparing two values with `==` takes `jstrict` and `serde_json_borrow` the same time for MDN on the i9. In the other three cases, `jstrict` has the lowest time.

## Where other libraries are faster

I timed 1,348 pairs of an operation and an input, and generated most of the inputs to find weak spots. Another library was more than 5% faster in 494 of them on the i9 and in 469 on the M3 Max. About a third of the time, that was yyjson. In 230 and 201 of the pairs, one of the Rust crates was faster. These are the main cases.

<!-- table: lost faster -->

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use a sensor | 2,841 | **2,298**<br>yyjson (C) |
| Read and use the map, µs | 8,546 | **6,055**<br>yyjson (C) |
| Read and use 20 bytes | 218 | **133**<br>yyjson (C) |
| Read and use strings with an escape, µs | 32 | **12**<br>simdjson (C++) |
| Read the papers to change them, ms | 18 | **13**<br>`sonic-rs` |
| Read a sensor into a type | 3,732 | **2,772**<br>glaze (C++) |
| Check 1 byte | 40 | **19**<br>`serde_json` |
| Look up fields in a sensor | 1,769 | **748**<br>simdjson On-Demand (C++), lazy |
| Look up fields at the start of 1&nbsp;MB | 845,400 | **1,190**<br>`sonic-rs`, lazy |
| Write the poems, µs | 1,547 | **985**<br>yyjson (C) |
| Write a sensor from a type | 2,011 | **1,545**<br>glaze (C++) |
| Compare the map, µs | 1,595 | **930**<br>sonic-cpp (C++) |

<details>
<summary>On the Apple M3 Max</summary>

|  | `jstrict` | Fastest other |
|---|--:|:--|
| Read and use the map, µs | 2,419 | **1,634**<br>yyjson (C) |
| Read and use 20 bytes | 73 | **52**<br>yyjson (C) |
| Read and use strings with an escape | 10,470 | **3,728**<br>simdjson (C++) |
| Read the papers to change them, µs | 4,312 | **3,094**<br>`sonic-rs` |
| Read a sensor into a type | 1,466 | **910**<br>glaze (C++) |
| Check 1 byte | 12 | **7.3**<br>glaze (C++) |
| Look up fields in a sensor | 643 | **313**<br>simdjson On-Demand (C++), lazy |
| Look up fields at the start of 1&nbsp;MB | 376,500 | **525**<br>`sonic-rs`, lazy |
| Write the poems, µs | 323 | **248**<br>yyjson (C) |
| Write a sensor from a type | 675 | **571**<br>glaze (C++) |
| Compare the map, µs | 353 | **323**<br>yyjson (C) |

</details>

<!-- /table -->

- Going through a tree takes longer in `jstrict`, and more so if it holds many numbers. It goes over the digits of a number twice, once while it reads and once when you ask for the value.
- A lazy reader stops at the field that you want. `jstrict` checks the whole text first, so it also finds a mistake behind the field.
- `String` always allocates, and `std::string` in C++ doesn't for a short text. That matters when you read your own types with many short strings.

## Older x86 CPUs

`jstrict` picks the instructions when your program runs. It uses AVX2 to read a text into a `Document`, a `Value` or a `RawValue`. The table shows the times on the i9 with AVX2 and with only SSE2. For these two documents, AVX2 gains 11% at most. Writing always uses SSE2. So does reading your own types, except where `jstrict` steps over [a whole value](simd.md#instruction-sets).

<!-- table: own levels -->

|  | AVX2 | SSE2 |
|---|--:|--:|
| Read the tweets, µs | 419 | 414 |
| Read a sensor | 1,323 | 1,390 |
| Read the tweets to change them, µs | 531 | 563 |
| Read a sensor to change it | 2,260 | 2,380 |
| Check the tweets, µs | 346 | 350 |
| Check a sensor | 948 | 1,064 |

<!-- /table -->

## How I measured

- Every library does the same work. Before the measurement, I compared the values that each library read with those of `jstrict`. An input that a library refuses is left out for that library.
- For each library I timed the fastest call that its documentation offers for the job. `simd-json` has three kinds of trees, for example, and the tables show the one with the lowest time.
- RapidJSON and sonic-cpp don't check whether a text is UTF-8. I left them in the tables, because that is how people use them.
- All libraries allocate with jemalloc 5.4.0, also those in C and C++.
- Rust code is built with Rust 1.100.1 in release mode, with thin LTO and one codegen unit. C and C++ code is built with clang and `-O3`, in version 23.1.8 on the i9 and Apple's 21.0.0 on the M3 Max. On the i9, sonic-cpp is built with gcc 16.2.1.
- No build is for a specific CPU. `sonic-rs` picks its instructions when it is compiled, so it doesn't use AVX2 on the i9. It would with `-C target-cpu=x86-64-v3`.
- For the documents in the tables of each task, and for MDN and npm, a time is the median of at least twelve runs. For all other inputs, it is the median of three on the i9 and of six on the M3 Max. Two texts of 64&nbsp;MB ran only once on the i9. In a run, all libraries take turns seven times, with the documents in a new order each time.
- For the documents in the tables, I compared one half of the runs with the other. Nine of ten times differ by less than 1.1% on the i9 and by less than 2.8% on the M3 Max. I treat differences below 5% as a tie.
- On the i9, a time also depends on where the compiler puts a jump. I made a second build with the jumps in other places, and nine of ten times were within 15% of those of the first one. There, another library was more than 5% faster in 473 of 1,342 pairs.
- I haven't timed libraries for other languages, such as `sonic` for Go.

## Libraries

I measured `jstrict` 1.2.0 on 1 January 2027 against these versions.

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
