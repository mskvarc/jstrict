# The SIMD code of `jstrict`

This page is for people who want to read, judge or change the SIMD code. It assumes that you know roughly what a vector and a mask are. If you don't, the [short version](../README.md#what-makes-it-fast) is a better start.

## What it is built for

In [the benchmarked documents](benchmarks.md#inputs), most keys and strings are short. In `twitter.json`, two thirds have 16 bytes or fewer, and in the sensor documents nine out of ten do. Less than 2% have an escape.

- There is no first pass that lists the positions of all tokens. The parser goes from token to token, and the vectors help it to find where the current one ends.
- The next token can't be loaded before that end is known, unless the CPU can guess it. So a kernel that answers sooner beats one that tests more bytes.

`jstrict` checks UTF-8 before all that, while it copies the text for the parser. The copy goes in blocks of 64 bytes, and a block of ASCII needs no check. A character of several bytes has no ASCII byte in it, so it can't cross from a block with other bytes into a block of ASCII. The [`simdutf8`](https://crates.io/crates/simdutf8) crate therefore checks only the stretches of blocks that aren't ASCII. In `twitter.json` they are about a quarter of the text. If such a stretch passes 4 KB, `simdutf8` checks the rest of the text in one piece. After that, the parser only looks for ASCII bytes and can step over all others.

`Document::parse_owned` keeps the buffer that it gets and makes no copy, so `simdutf8` checks that buffer as a whole. `from_str`, `from_str_seed` and `RawValue::parse` take a `&str`, which is UTF-8 already. They copy it and don't check it again.

## The end of a string

Three kinds of bytes can't be in a string as they are. These are the quotation mark `0x22`, the backslash `0x5C` and everything below `0x20`. If you flip the bit `0x02` of every byte, the quotation mark becomes `0x20`, right after the control characters. One comparison then finds both.

```text
stop = ((b ^ 0x02) <= 0x20)
     | (b == 0x5C)
```

SSE2 and AVX2 compare bytes only as signed numbers. So the kernels for x86-64 flip the bit `0x80` in the same step, which turns the order of unsigned bytes into that of signed ones. The comparison is then `(b ^ 0x82) < 0xA1` with signed bytes, and it marks the same bytes. The SSE2 test of 64 bytes at once is the exception. It takes the smallest of four bytes, and SSE2 has a minimum only for unsigned bytes.

With SSE2, AVX2 and NEON, the first 16 bytes of a key are tested together. Portable code takes them as two words of 8 bytes. On x86-64, the first 16 bytes of a string value are tested together too. NEON takes longer to hand a mask to the integer registers. There, and in portable code, the first 24 bytes of a value are tested as three words of 8 bytes. What is longer goes on in blocks of 64 bytes.

A key also has a branch for each length up to 15. The same keys come again and again, so the CPU guesses the length and loads the next token early.

## The digits of a number

On AArch64 and in portable code, the parser takes 8 bytes as one number. A byte below `0` borrows in a subtraction. A byte above `9` reaches its highest bit in an addition. So an addition and a subtraction side by side mark the first byte that isn't a digit.

```text
other = ((w + 0x4646464646464646) | (w - 0x3030303030303030))
      & 0x8080808080808080
```

A number with 8 digits or more takes a second step, and the CPU has to guess whether there is one. On x86-64, the parser counts 16 digits at once with SSE2, so nearly every number takes one step. There, a list of integers with 1 to 9 digits takes 0.7 to 0.8 times as long as with words of 8 bytes.

## Whitespace

Counting whitespace with SIMD is slower than a loop. With a count, the CPU has to wait before it can load the next token. In a loop, it guesses when the loop ends and goes on.

In an indented text, the parser can guess how the next line starts. It is as deep as the last one, or one level further in after an opening bracket, or one further out before a closing one. The parser loads the next token from there. A comparison checks that only the expected whitespace is in front of it, and the CPU goes on without waiting for the result.

If the guess is wrong, the parser reads the whitespace in a loop and remembers the new depth for the next line. In compact text, this costs up to about 2% of the time.

## Text that is known to be JSON

The iterators that `RawValue::view` returns step over whole values, and they don't have to check them again. They turn 64 bytes into four numbers with one bit for each byte. They mark the quotation marks, the backslashes, the opening brackets and the closing brackets. The rest is arithmetic.

```text
text    {"a}":[1]}
quotes   1  1
inside   111
closing         11
```

Quotation marks that a backslash escapes are removed first. A bit of `inside` is set if the number of quotation marks up to and including that byte is odd, and six shifts compute that for all 64 bytes. The `}` in the key is inside, so it doesn't count.

If an array or an object goes on in the next block, `jstrict` counts the closing brackets in that block. If there are fewer of them than there are open arrays and objects, the value can't end there, and `jstrict` goes on to the block after it.

## Writing

A string of 4 to 64 bytes is copied in two pieces, one from its start and one from its end, and the pieces may overlap. The search for a byte that needs an escape uses the bytes that are still in registers from the copy. A longer string is copied and searched 64 bytes at a time.

On a 64-bit target, a `Value` stores a string of up to 24 bytes inside itself. All 24 bytes are copied, so every length takes the same steps.

A `Document` copies a string without an escape straight from its source and doesn't search it.

## Instruction sets

| Target | Kernels | Vector |
|---|---|--:|
| x86-64 | AVX2 | 32&nbsp;bytes |
| x86-64 | SSE2 | 16&nbsp;bytes |
| AArch64, little-endian | NEON | 16&nbsp;bytes |
| All others | [Portable code](../src/scan/portable.rs) | none |

AVX2 is used to read a text into a `Document`, a `Value` or a `RawValue`, and in `RawValue::view`. `Reader::read_raw` uses it to step over an array or an object. `from_str` uses it to step over a member that your type doesn't have, and to find the end of a `Value`, `NumberBuf` or `RawValue` field. Everything else uses the instructions that every x86-64 CPU has. That is the case for the rest of `Reader`, for the other fields of your type, and for writing.

Finding out what the CPU can do takes longer than scanning a short string. The choice is therefore made once for a whole text or a whole value, and in the iterators of `RawValue::view` at most once for each 64 bytes. The parser is compiled once for each level. A function call for each string would also take longer than the scan, so everything between the parser and a kernel is inlined.

`jstrict` asks the CPU itself, because it also has to work without the standard library. The answer is kept in an atomic. A build for `x86-64-v3` has only the AVX2 copy of the parser and never asks.

Portable code tests a string 8 bytes at a time as one number. `--cfg jstrict_scalar` selects it on every target. `--cfg jstrict_level="sse2"` turns AVX2 off in a build that would otherwise ask. Neither changes what `simdutf8` does.

## Why the `unsafe` code is sound

- Each level is a type, and a value of it can only be made where the CPU has the instructions. So having such a value is the proof that they may run.
- The text that the parser reads has 64 zero bytes after it, and no load is longer than that. A zero byte is a control character, and it is neither a digit nor whitespace, so every kernel stops there. On Unix, a test places these buffers in front of a page that can't be read.
- The parser steps over bytes without a check only if a kernel or a comparison has shown that none of them is zero. Every kernel is tested for this with every byte in every position.
- The parser treats its copy of a text as a `str` without another check. Either `jstrict` checked the bytes while it copied them, or the caller passed a `&str`. A test compares that check with the one of the standard library, with whole and broken characters at every border of a block.
- Miri runs the unit tests with SSE2, with NEON and with the portable code, and the tests of the kernels also with AVX2.

## What didn't work

- A branch for each length of a string value or a number, as keys have it. Some files were read up to 1.2 times as fast, but strings with random lengths took two to three times as long. The CPU can't guess those.
- Counting whitespace in words of eight bytes. In one indented file, that saved 12 to 19% of the instructions and took 21 to 44% more time. What stayed is a comparison with eight spaces, for long whitespace after a colon or around the whole text.
- A level for SSE4.2. Files took between 2% less and 6% more time than with SSE2, and each level is another copy of the parser.
- Vectors for the digits after the point, in the parser on AArch64. NEON takes longer to give an answer than a test of eight bytes as one number. Files with many decimals took about 1.2 times as long on the M3 Max. The code that reads your own types still uses them.
- Testing the first 16 bytes of a value as two words without a branch between them. Every token then waits for both, and documents with short strings took 1.1 to 1.2 times as long on the M3 Max.
- AVX2 for the first 32 bytes of a string value. Strings of random lengths up to 63 bytes took 1.15 times as long on the i9, and the benchmarked files stayed within 3%.
- Checking stretches of UTF-8 together when fewer than 512 bytes of ASCII lie between them. That saves calls of the check, and `twitter.json` still took 1.5% longer on the i9.
