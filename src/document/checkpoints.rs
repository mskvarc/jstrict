//! Finds the line and column of a position in a text.
//!
//! Counting them from the start of the text for every value would add up to quadratic time. So a long text has a
//! checkpoint every [`STEP`] bytes, and only the bytes after the last one are counted.

#[cfg(test)]
mod tests;

use crate::{location::Passed, memory};
use alloc::vec::Vec;
use core::{
    iter,
    sync::atomic::{AtomicU32, Ordering},
};

/// The number of bytes from one checkpoint to the next.
const STEP: usize = 1024;

/// How long a text has to be to get checkpoints. Counting through a shorter one takes no longer than the allocation of
/// the list, which every document would pay for.
const NEEDED_FROM: usize = 4 * STEP;

/// What comes before each checkpoint of a text, in the order of the text.
///
/// Most documents are never asked for a line, so a checkpoint is only filled in when it's first needed. That happens
/// behind a shared reference, and possibly from several threads. They all find the same numbers, so it doesn't matter
/// which of them writes one, or how often.
#[derive(Default)]
pub(super) struct Checkpoints {
    /// The first one is [`STEP`] bytes into the text. In a short text, or if there's no memory for the list, it stays
    /// empty, and every position is counted from the start.
    found: Vec<Checkpoint>,
}

/// What comes before a position in a text, once it has been counted.
#[derive(Default)]
struct Checkpoint {
    /// The number of lines that have ended plus one, or 0 if they haven't been counted yet.
    lines: AtomicU32,
    /// The number of characters since the last line ended plus one, or 0 if they haven't been counted yet.
    characters: AtomicU32,
}

impl Checkpoints {
    /// Creates the checkpoints for a text of `length` bytes.
    #[inline]
    pub(super) fn new(length: usize) -> Checkpoints {
        if length < NEEDED_FROM {
            return Checkpoints::default();
        }
        let Ok(mut found) = memory::list(length / STEP) else {
            return Checkpoints::default();
        };
        found.extend(iter::repeat_with(Checkpoint::default).take(length / STEP));
        Checkpoints { found }
    }

    /// Counts what comes before the byte at `offset` of `source`, which has to be the text of these checkpoints.
    pub(super) fn before(&self, source: &[u8], offset: usize) -> Passed {
        let last = offset / STEP;
        // The nearest checkpoint that's already known, where number 0 is the start of the text.
        let known = (1..=last).rev().find_map(|number| Some((number, self.checkpoint(number)?.get()?)));
        let (known, mut passed) = known.unwrap_or_default();
        for number in known + 1..=last {
            passed = passed.and(source.get((number - 1) * STEP..number * STEP).unwrap_or_default());
            if let Some(checkpoint) = self.checkpoint(number) {
                checkpoint.set(passed);
            }
        }
        passed.and(source.get(last * STEP..offset).unwrap_or_default())
    }

    /// Returns the checkpoint that is `number * STEP` bytes into the text.
    fn checkpoint(&self, number: usize) -> Option<&Checkpoint> {
        self.found.get(number.checked_sub(1)?)
    }
}

impl Checkpoint {
    /// Returns what comes before the checkpoint, if that's known.
    ///
    /// Another thread may have written only one of the two numbers so far, or this thread may see only one of them. Any
    /// number that is there is right, because every thread writes the same one.
    fn get(&self) -> Option<Passed> {
        let read = |number: &AtomicU32| usize::try_from(number.load(Ordering::Relaxed).checked_sub(1)?).ok();
        Some(Passed {
            lines: read(&self.lines)?,
            characters: read(&self.characters)?,
        })
    }

    /// Records that `passed` comes before the checkpoint.
    fn set(&self, passed: Passed) {
        // A text has at most `u32::MAX` bytes, and fewer than that before its last checkpoint, so both numbers fit.
        if let (Ok(lines), Ok(characters)) = (u32::try_from(passed.lines + 1), u32::try_from(passed.characters + 1)) {
            self.lines.store(lines, Ordering::Relaxed);
            self.characters.store(characters, Ordering::Relaxed);
        }
    }
}
