//! Which level the CPU at hand has.
//!
//! The standard library can tell, but the crate has to work without it, so this asks the CPU itself. It does so once
//! and keeps the answer. Several threads may ask at the same time, and all of them get the same answer.
//!
//! A CPU can have AVX2 while the operating system doesn't keep the registers of AVX when it switches between threads.
//! `XGETBV` tells whether it does, and only then there's an [`Avx2`].

#[cfg(test)]
use crate::scan::portable::Portable;
use crate::scan::{
    level::{Level, Task},
    x86_64::{Avx2, Sse2, Sse42},
};
use core::{
    arch::x86_64::{__cpuid, _xgetbv, CpuidResult},
    sync::atomic::{AtomicU8, Ordering},
};

/// Whether every CPU that this build is for has the instructions of [`Avx2`].
const ALWAYS_AVX2: bool = cfg!(all(
    target_feature = "avx2",
    target_feature = "bmi1",
    target_feature = "bmi2",
    target_feature = "fma",
    target_feature = "lzcnt",
    target_feature = "movbe",
    target_feature = "popcnt"
));

/// Nobody has asked the CPU yet.
const UNKNOWN: u8 = 0;
/// The CPU has the instructions of [`Sse2`].
const SSE2: u8 = 1;
/// The CPU has the instructions of [`Sse42`].
const SSE42: u8 = 2;
/// The CPU has the instructions of [`Avx2`].
const AVX2: u8 = 3;

/// The highest level that the build allows. `--cfg jstrict_level="..."` sets it, which is how the tests and the
/// benchmarks reach the lower ones.
const HIGHEST: u8 = if cfg!(jstrict_level = "sse2") {
    SSE2
} else if cfg!(jstrict_level = "sse42") {
    SSE42
} else {
    AVX2
};

/// What the CPU has answered. No other memory depends on it, so `Relaxed` is enough everywhere.
static ANSWER: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Does `task` at the best level that the CPU has.
#[expect(unsafe_code, reason = "this is where a level comes from")]
#[inline]
pub(crate) fn at_best_level<T: Task>(task: T) -> T::Answer {
    if ALWAYS_AVX2 {
        return baseline().run(task);
    }
    match highest() {
        // SAFETY: the CPU has said that it has these instructions.
        AVX2 => unsafe { Avx2::assume_present() }.run(task),
        // SAFETY: the CPU has said that it has these instructions.
        SSE42 => unsafe { Sse42::assume_present() }.run(task),
        _ => Sse2.run(task),
    }
}

/// Does `task` at every level that the CPU has, and at the portable one, so that a test sees all of them.
#[cfg(test)]
#[expect(unsafe_code, reason = "this is where a level comes from")]
pub(crate) fn at_every_level<T: Task + Copy>(task: T) {
    Portable.run(task);
    Sse2.run(task);
    if highest() >= SSE42 {
        // SAFETY: the CPU has said that it has these instructions.
        unsafe { Sse42::assume_present() }.run(task);
    }
    if highest() >= AVX2 {
        // SAFETY: the CPU has said that it has these instructions.
        unsafe { Avx2::assume_present() }.run(task);
    }
    baseline().run(task);
}

/// Returns the number of the best level that the CPU has.
#[inline]
pub(super) fn highest() -> u8 {
    match ANSWER.load(Ordering::Relaxed) {
        UNKNOWN => ask(),
        answer => answer,
    }
}

/// Asks the CPU, and keeps the answer.
#[cold]
#[inline(never)]
fn ask() -> u8 {
    let answer = present().min(HIGHEST);
    ANSWER.store(answer, Ordering::Relaxed);
    answer
}

/// Returns the number of the best level that the CPU and the operating system have.
///
/// The bits are those of "CPUID - CPU Identification" in volume 2 of the "Intel 64 and IA-32 Architectures Software
/// Developer's Manual". AMD has LZCNT under the name ABM, at the same bit.
fn present() -> u8 {
    // Miri doesn't know the instruction, and an enclave can't trust its answer.
    if cfg!(any(miri, target_env = "sgx")) {
        return SSE2;
    }
    let highest_leaf = leaf(0).eax;
    let basic = leaf(1).ecx;
    // SSSE3, SSE4.1, SSE4.2 and POPCNT.
    if !has(basic, &[9, 19, 20, 23]) {
        return SSE2;
    }
    // FMA, MOVBE, OSXSAVE and AVX.
    if highest_leaf < 7 || !has(basic, &[12, 22, 27, 28]) || !keeps_the_registers_of_avx() {
        return SSE42;
    }
    let extended = if leaf(0x8000_0000).eax > 0x8000_0000 { leaf(0x8000_0001).ecx } else { 0 };
    // BMI1, AVX2 and BMI2, and then LZCNT.
    if has(leaf(7).ebx, &[3, 5, 8]) && has(extended, &[5]) { AVX2 } else { SSE42 }
}

/// Whether all of these bits are set in `register`.
fn has(register: u32, bits: &[u32]) -> bool {
    bits.iter().all(|bit| register >> bit & 1 == 1)
}

/// Returns what the CPU says about itself in this leaf.
#[expect(
    unsafe_code,
    reason = "the function is safe to call in newer versions of Rust, but not in the oldest one that the crate supports"
)]
fn leaf(number: u32) -> CpuidResult {
    // A pointer to an unsafe function takes both, so neither version has something to warn about.
    let cpuid: unsafe fn(u32) -> CpuidResult = __cpuid;
    // SAFETY: every CPU with 64 bits has the instruction, and it reads no memory.
    unsafe { cpuid(number) }
}

/// Whether the operating system keeps the registers of AVX for each thread. The CPU has to have OSXSAVE.
#[expect(unsafe_code, reason = "there is no safe way to ask")]
fn keeps_the_registers_of_avx() -> bool {
    // SAFETY: `present` only asks after it has seen OSXSAVE, which says that the instruction may be used.
    let kept = unsafe { _xgetbv(0) };
    // The bits for the registers of SSE and for the upper halves of those of AVX.
    kept & 0b110 == 0b110
}

#[cfg(all(
    target_feature = "avx2",
    target_feature = "bmi1",
    target_feature = "bmi2",
    target_feature = "fma",
    target_feature = "lzcnt",
    target_feature = "movbe",
    target_feature = "popcnt"
))]
mod known {
    //! The baseline of a build for CPUs with AVX2.

    pub(crate) use crate::scan::x86_64::Avx2 as Baseline;

    /// Returns the level that every CPU has that this build is for.
    #[expect(unsafe_code, reason = "this is where a level comes from")]
    #[inline]
    pub(crate) fn baseline() -> Baseline {
        // SAFETY: the build is for CPUs with these instructions, so the compiler already uses them everywhere.
        unsafe { Baseline::assume_present() }
    }
}

#[cfg(not(all(
    target_feature = "avx2",
    target_feature = "bmi1",
    target_feature = "bmi2",
    target_feature = "fma",
    target_feature = "lzcnt",
    target_feature = "movbe",
    target_feature = "popcnt"
)))]
mod known {
    //! The baseline of a build for any CPU.

    pub(crate) use crate::scan::x86_64::Sse2 as Baseline;

    /// Returns the level that every CPU has that this build is for.
    #[inline]
    pub(crate) fn baseline() -> Baseline {
        Baseline
    }
}

pub(crate) use crate::scan::x86_64::choice::known::{Baseline, baseline};

#[cfg(test)]
mod tests {
    use crate::scan::x86_64::choice::{AVX2, HIGHEST, SSE2, highest};

    /// The tests leave out what the CPU doesn't have. So a build that forces a level has to say so if it's not the one
    /// that runs, and a build for any CPU has to agree with the standard library.
    #[test]
    fn the_level_is_the_one_that_the_cpu_and_the_build_have() {
        if cfg!(any(jstrict_level = "sse2", jstrict_level = "sse42", jstrict_level = "avx2")) {
            assert_eq!(highest(), HIGHEST);
        }
        #[cfg(feature = "std")]
        if HIGHEST == AVX2 {
            let has_avx2 = std::is_x86_feature_detected!("avx2")
                && std::is_x86_feature_detected!("bmi1")
                && std::is_x86_feature_detected!("bmi2")
                && std::is_x86_feature_detected!("fma")
                && std::is_x86_feature_detected!("lzcnt")
                && std::is_x86_feature_detected!("movbe");
            assert_eq!(highest() == AVX2, has_avx2 && !cfg!(miri));
        }
        assert!(highest() >= SSE2);
    }
}
