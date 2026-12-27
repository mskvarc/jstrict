//! The choice of a level on a target whose CPUs all have the same one.

#[cfg(test)]
use crate::scan::portable::Portable;
use crate::scan::{
    Baseline,
    level::{Level, Task},
};

/// Returns the level that every CPU of the target has.
#[inline]
pub(crate) fn baseline() -> Baseline {
    Baseline
}

/// Does `task` at the best level that the CPU has.
#[inline]
pub(crate) fn at_best_level<T: Task>(task: T) -> T::Answer {
    baseline().run(task)
}

/// Does `task` at every level that the CPU has, and at the portable one, so that a test sees all of them.
#[cfg(test)]
pub(crate) fn at_every_level<T: Task + Copy>(task: T) {
    Portable.run(task);
    baseline().run(task);
}
