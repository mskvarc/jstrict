//! The levels of `x86_64`.
//!
//! Every CPU has SSE2, so [`Sse2`] can be used anywhere. The other two only exist where `choice` has asked the CPU, or
//! where the whole build is for a CPU that has their instructions. Then the CPU isn't asked at all, and that level is
//! the baseline.

mod avx2;
pub(super) mod choice;
pub(super) mod sse2;

use crate::scan::{
    level::{Level, Task},
    strings::StringScan,
    structure::{Marks, StructureScan},
};

/// The level that every CPU has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sse2;

/// The level of a CPU with SSSE3, SSE4.1, SSE4.2 and POPCNT, as most have been since about 2010.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sse42(());

/// The level of a CPU with AVX2, BMI1, BMI2, LZCNT, MOVBE and FMA, as most have been since about 2013.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Avx2(());

impl Sse42 {
    /// # Safety
    ///
    /// The CPU has every instruction that the type names.
    #[expect(unsafe_code, reason = "the level is the proof that the CPU has its instructions")]
    #[inline]
    unsafe fn assume_present() -> Sse42 {
        Sse42(())
    }
}

impl Avx2 {
    /// # Safety
    ///
    /// The CPU has every instruction that the type names, and those of [`Sse42`]. The operating system keeps the
    /// registers of AVX.
    #[expect(unsafe_code, reason = "the level is the proof that the CPU has its instructions")]
    #[inline]
    unsafe fn assume_present() -> Avx2 {
        Avx2(())
    }
}

impl Level for Sse2 {
    #[inline(never)]
    fn run<T: Task>(self, task: T) -> T::Answer {
        task.at(self)
    }
}

impl Level for Sse42 {
    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn run<T: Task>(self, task: T) -> T::Answer {
        // SAFETY: an `Sse42` only exists where the CPU has these instructions.
        unsafe { with_sse42(self, task) }
    }
}

impl Level for Avx2 {
    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn run<T: Task>(self, task: T) -> T::Answer {
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        unsafe { with_avx2(self, task) }
    }
}

/// Does `task` with the instructions of [`Sse42`] all through.
#[inline(never)]
#[target_feature(enable = "ssse3,sse4.1,sse4.2,popcnt")]
fn with_sse42<T: Task>(level: Sse42, task: T) -> T::Answer {
    task.at(level)
}

/// Does `task` with the instructions of [`Avx2`] all through.
#[inline(never)]
#[target_feature(enable = "avx2,bmi1,bmi2,fma,lzcnt,movbe,popcnt")]
fn with_avx2<T: Task>(level: Avx2, task: T) -> T::Answer {
    task.at(level)
}

/// `sse2` marks each byte that [`StringScan`] calls a stop and no other, and the lowest mark belongs to the first one.
impl StringScan for Sse2 {
    const VALUES_IN_BLOCKS: bool = true;

    #[inline]
    fn stop_in_16(self, block: &[u8; 16]) -> Option<usize> {
        sse2::stop_in_block(block)
    }

    #[inline]
    fn stop_in_32(self, block: &[u8; 32]) -> Option<usize> {
        sse2::stop_in_32(block)
    }

    #[inline]
    fn stop_in_64(self, block: &[u8; 64]) -> Option<usize> {
        sse2::stop_in_64(block)
    }
}

/// Nothing after SSE2 finds these bytes faster in 16 bytes.
impl StringScan for Sse42 {
    const VALUES_IN_BLOCKS: bool = true;

    #[inline]
    fn stop_in_16(self, block: &[u8; 16]) -> Option<usize> {
        sse2::stop_in_block(block)
    }

    #[inline]
    fn stop_in_32(self, block: &[u8; 32]) -> Option<usize> {
        sse2::stop_in_32(block)
    }

    #[inline]
    fn stop_in_64(self, block: &[u8; 64]) -> Option<usize> {
        sse2::stop_in_64(block)
    }
}

/// `avx2` marks each byte that [`StringScan`] calls a stop and no other, and the lowest mark belongs to the first one.
impl StringScan for Avx2 {
    const VALUES_IN_BLOCKS: bool = true;

    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn stop_in_16(self, block: &[u8; 16]) -> Option<usize> {
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        let marks = unsafe { avx2::marks_in_16(block) };
        (marks != 0).then(|| marks.trailing_zeros() as usize)
    }

    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn stop_in_32(self, block: &[u8; 32]) -> Option<usize> {
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        let marks = unsafe { avx2::marks_in_32(block) };
        (marks != 0).then(|| marks.trailing_zeros() as usize)
    }

    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn stop_in_64(self, block: &[u8; 64]) -> Option<usize> {
        let ([low, high], []) = block.as_chunks::<32>() else { return Some(0) };
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        let low = unsafe { avx2::marks_in_32(low) };
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        let high = unsafe { avx2::marks_in_32(high) };
        let marks = u64::from(low) | u64::from(high) << 32;
        (marks != 0).then(|| marks.trailing_zeros() as usize)
    }
}

impl StructureScan for Sse2 {
    #[expect(unsafe_code, reason = "the compiler does not know that every target of this module has the vectors")]
    #[inline]
    fn marks_in_64(self, block: &[u8; 64]) -> Marks {
        // SAFETY: `scan` declares this module only for targets that have SSE2.
        unsafe { sse2::structure(sse2::in_four(block)) }
    }
}

/// Nothing after SSE2 finds these bytes faster in 16 bytes.
impl StructureScan for Sse42 {
    #[inline]
    fn marks_in_64(self, block: &[u8; 64]) -> Marks {
        Sse2.marks_in_64(block)
    }
}

impl StructureScan for Avx2 {
    #[expect(unsafe_code, reason = "a function for a feature is only safe to call where the CPU has it")]
    #[inline]
    fn marks_in_64(self, block: &[u8; 64]) -> Marks {
        const NOTHING: &[[u8; 32]; 2] = &[[0; 32]; 2];
        let (blocks, _) = block.as_chunks::<32>();
        let blocks = blocks.first_chunk().unwrap_or(NOTHING);
        // SAFETY: an `Avx2` only exists where the CPU has these instructions.
        unsafe { avx2::structure(blocks) }
    }
}
