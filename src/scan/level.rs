//! What the CPU can do, and loops that are compiled for it.
//!
//! A vector instruction is only inlined into a function that's compiled for a CPU that has it. If a loop called a
//! kernel for AVX2 from code for every CPU, each scan would be a call, and that takes longer than the scan itself. So
//! the choice isn't made for a scan but for a whole [`Task`], such as parsing one text. The task is generic over a
//! [`Level`], and `at_best_level` runs the copy of it that's compiled for the CPU at hand.
//!
//! A level is a value without a size. It only exists where the CPU has its instructions, so whoever holds one can use
//! them without asking again. Each of its kernels relies on that.
//!
//! This only works if everything between [`Task::at`] and a kernel is inlined. A function in between that isn't gets
//! compiled for every CPU, and then each instruction in the kernel is a call. That's what `#[inline(always)]` is for in
//! the functions that take a level.

use crate::scan::{strings::StringScan, structure::StructureScan};

/// A set of instructions that the CPU at hand has, with the kernels that use them.
pub(crate) trait Level: Copy + StringScan + StructureScan {
    /// Does `task` in a function of its own that's compiled for this level.
    fn run<T: Task>(self, task: T) -> T::Answer;
}

/// Work that's compiled once for each level.
pub(crate) trait Task {
    /// What it returns.
    type Answer;

    /// Does the work with the kernels of `level`. An implementation is `#[inline(always)]`, and so is every function
    /// that it hands the level to.
    fn at<L: Level>(self, level: L) -> Self::Answer;
}
