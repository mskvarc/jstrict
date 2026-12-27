//! Finds the byte that ends a string or a run of digits, many bytes at a time.
//!
//! `word` looks at eight bytes as one number, on every target. [`stop_in_block`] looks at a block of 16 bytes, which is
//! enough for most keys. On `aarch64` and `x86_64` it's a kernel for the vectors of the target, NEON or SSE2. Every
//! other build uses the one in `portable`, which takes the block as two words. That includes a big-endian `aarch64` and
//! a target whose vectors are turned off, and `--cfg jstrict_scalar` chooses it everywhere. No kernel is chosen at run
//! time, because testing for a CPU feature costs more than scanning a short string.
//!
//! The parser wants the first byte of a block that can't be in a string as it is. Code that writes a string wants all
//! of them. [`stops_in_block`] returns those as [`stops`], and [`stops_in_blocks`] does it for 64 bytes at once.
//!
//! # What the parser relies on
//!
//! The parser steps over the bytes before an answer without a check, so its memory safety rests on the answers of
//! [`stop_in_block`], [`stop`] and [`digits`]: no byte that they pass over is a zero byte. `tests` checks each of them
//! for every byte at every position, and checks the kernel of the build along with the portable one.
//!
//! The writer doesn't rely on any of them for that. Whatever [`stops_in_block`] and [`stops_in_blocks`] answer, what it
//! writes is UTF-8, as `write::escaped_copy` explains. But with a wrong answer the text it writes wouldn't be JSON.
//!
//! This file is the only one that names a target.

/// Expands to the items of the first block whose condition the build meets.
///
/// It has the syntax and the name of the `cfg-if` crate, because `rustfmt` only follows a module declared inside a
/// macro if the macro has this name.
macro_rules! cfg_if {
    (if #[cfg($first:meta)] { $($one:item)* } else if #[cfg($second:meta)] { $($two:item)* } else { $($three:item)* }) => {
        $(#[cfg($first)] $one)*
        $(#[cfg(all(not($first), $second))] $two)*
        $(#[cfg(not(any($first, $second)))] $three)*
    };
}

pub(crate) mod stops;
#[cfg(test)]
mod tests;
mod word;

pub(crate) use crate::scan::word::{digits, stop};

cfg_if! {
    if #[cfg(all(target_arch = "aarch64", target_feature = "neon", target_endian = "little", not(jstrict_scalar)))] {
        mod neon;
        #[cfg(test)]
        mod portable;
        pub(crate) use crate::scan::neon::{WIDTH, stop_in_block, stops_in_block, stops_in_blocks};
    } else if #[cfg(all(target_arch = "x86_64", target_feature = "sse2", not(jstrict_scalar)))] {
        #[cfg(test)]
        mod portable;
        mod sse2;
        pub(crate) use crate::scan::sse2::{WIDTH, stop_in_block, stops_in_block, stops_in_blocks};
    } else {
        mod portable;
        pub(crate) use crate::scan::portable::{WIDTH, stop_in_block, stops_in_block, stops_in_blocks};
    }
}
