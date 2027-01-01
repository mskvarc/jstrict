//! Finds the byte that ends a string or a run of digits, many bytes at a time.
//!
//! `word` looks at eight bytes as one number, on every target, and `digits` turns eight digits into an integer that way.
//! Everything longer is a kernel for the vectors of the target. `aarch64` has NEON. `x86_64` has SSE2, and a CPU can have
//! more, so there are kernels for several of them. Every other build uses the ones in `portable`, which take a block as
//! words. That includes a big-endian `aarch64` and a target whose vectors are turned off, and `--cfg jstrict_scalar` chooses
//! them everywhere.
//!
//! A kernel is reached in one of two ways. A loop that's worth compiling several times is a [`Task`](level::Task), and
//! [`at_best_level`] runs it with the kernels for the CPU at hand. Testing for a CPU feature costs more than scanning a
//! short string, so that choice is made once for a whole text. All other code uses [`baseline`] or functions such as
//! [`stop_in_block`], which take what every CPU of the target has.
//!
//! The parser wants the first byte of a block that can't be in a string as it is, which `strings` describes. Code that
//! writes a string wants all of them. [`stops_in_block`] returns those as [`stops`], and [`stops_in_blocks`] does it for
//! 64 bytes at once. [`has_stop_within`] only says whether there is one, in a text that's stored in a block and may be shorter.
//!
//! # What the parser relies on
//!
//! The parser steps over the bytes before an answer without a check, so its memory safety rests on the answers of
//! [`StringScan`](strings::StringScan), [`stop`], [`digits`] and [`digits_in_block`]: no byte that they pass over is a zero
//! byte. `tests` checks each of them for every byte at every position, and every kernel that the CPU has along with the
//! portable one. It rests on [`CopyUtf8`](utf8::CopyUtf8) too, whose answer makes a `str` of the copy.
//!
//! The writer doesn't rely on any of them for that. Whatever [`stops_in_block`] and [`stops_in_blocks`] answer, what it
//! writes is UTF-8, as `write::escaped_copy` explains. But with a wrong answer the text it writes wouldn't be JSON.
//!
//! This file and the parts of `x86_64` are the only ones that name a target.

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

pub(crate) mod children;
pub(crate) mod digits;
pub(crate) mod level;
mod skip;
pub(crate) mod stops;
pub(crate) mod strings;
mod structure;
#[cfg(test)]
mod tests;
pub(crate) mod utf8;
mod word;

pub(crate) use crate::scan::{digits::digits, skip::end_of_string, word::stop};

cfg_if! {
    if #[cfg(all(target_arch = "aarch64", target_feature = "neon", target_endian = "little", not(jstrict_scalar)))] {
        mod neon;
        mod one_level;
        #[cfg(test)]
        mod portable;
        pub(crate) use crate::scan::{
            neon::{Neon as Baseline, WIDTH, has_stop_within, stop_in_block, stops_in_block, stops_in_blocks, digits_in_block, last_integer, repeated, two_integers},
            one_level::{at_best_level, baseline},
        };
        #[cfg(test)]
        pub(crate) use crate::scan::one_level::at_every_level;
        /// Whether the parser counts the digits of a number with [`digits_in_block`], 16 at a time, and not with
        /// [`digits()`], eight at a time. A vector of this target takes longer than a word to hand its answer to the
        /// general registers, and a number waits for that answer.
        pub(crate) const DIGITS_IN_BLOCKS: bool = false;
    } else if #[cfg(all(target_arch = "x86_64", target_feature = "sse2", not(jstrict_scalar)))] {
        #[cfg(test)]
        mod portable;
        mod x86_64;
        pub(crate) use crate::scan::x86_64::{
            choice::{at_best_level, baseline},
            sse2::{WIDTH, has_stop_within, stop_in_block, stops_in_block, stops_in_blocks, digits_in_block, last_integer, repeated, two_integers},
        };
        #[cfg(feature = "serde")]
        pub(crate) use crate::scan::x86_64::choice::Baseline;
        #[cfg(test)]
        pub(crate) use crate::scan::x86_64::choice::at_every_level;
        /// Whether the parser counts the digits of a number with [`digits_in_block`], 16 at a time, and not with
        /// [`digits()`], eight at a time. A vector of this target hands its answer over as fast as a word does, and with
        /// 16 bytes a number of ordinary length needs no second step, whose jump the CPU would have to guess.
        pub(crate) const DIGITS_IN_BLOCKS: bool = true;
    } else {
        mod one_level;
        mod portable;
        pub(crate) use crate::scan::{
            one_level::{at_best_level, baseline},
            portable::{Portable as Baseline, WIDTH, has_stop_within, stop_in_block, stops_in_block, stops_in_blocks, digits_in_block, last_integer, repeated, two_integers},
        };
        #[cfg(test)]
        pub(crate) use crate::scan::one_level::at_every_level;
        /// Whether the parser counts the digits of a number with [`digits_in_block`], 16 at a time, and not with
        /// [`digits()`], eight at a time. Without vectors a block is two words, so it's the same work twice.
        pub(crate) const DIGITS_IN_BLOCKS: bool = false;
    }
}
