//! The locations of a text against a count from its start, one character at a time.

use crate::{
    document::{
        Document,
        checkpoints::{Checkpoints, STEP},
    },
    location::Passed,
};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::Ordering;
#[cfg(feature = "std")]
use std::{sync::Barrier, thread};

/// A text of nine steps with a line that is longer than one of them. Characters of two, three and four bytes stand across
/// its checkpoints.
fn text() -> String {
    let short = "a\u{e9}\n\u{20ac}\u{1d11e}\r\n".repeat(STEP / 5);
    let long = "\u{1d11e}\u{20ac}b\u{e9}".repeat(STEP / 3);
    let text = ["x", &*short, &*long, "\n", &*short].concat();
    let across = |number| text.char_indices().rfind(|(offset, _)| *offset < number * STEP).map(|(_, character)| character);
    assert_eq!([1, 2, 3].map(across), [Some('\u{1d11e}'), Some('\u{20ac}'), Some('\u{e9}')]);
    assert!((1..=3).all(|number| !text.is_char_boundary(number * STEP)));
    text
}

/// What lies before the characters of `text` around each checkpoint, and before some of the others, with their offsets.
fn locations(text: &str) -> Vec<(usize, Passed)> {
    let mut passed = Passed::default();
    let locations = text.char_indices().map(|(offset, character)| {
        let before = passed;
        passed = match character {
            '\n' => Passed {
                lines: passed.lines + 1,
                characters: 0,
            },
            _ => Passed {
                characters: passed.characters + 1,
                ..passed
            },
        };
        (offset, before)
    });
    locations.filter(|(offset, _)| (offset + 5) % STEP < 10 || offset % 97 == 0).collect()
}

/// The checkpoints that are filled in.
fn known(checkpoints: &Checkpoints) -> usize {
    checkpoints.found.iter().filter(|checkpoint| checkpoint.get().is_some()).count()
}

/// Asks new checkpoints of `text` for each of `locations` in turn.
fn check<'p>(text: &str, locations: impl Iterator<Item = &'p (usize, Passed)>) {
    let checkpoints = Checkpoints::new(text.len());
    for &(offset, passed) in locations {
        assert_eq!(checkpoints.before(text.as_bytes(), offset), passed, "{offset}");
    }
}

#[test]
fn a_location_is_the_same_in_whatever_order_it_is_asked_for() {
    let text = text();
    let locations = locations(&text);
    check(&text, locations.iter());
    check(&text, locations.iter().rev());
    check(&text, (0..7).flat_map(|first| locations.iter().skip(first).step_by(7)));
}

#[test]
fn checkpoints_are_filled_in_up_to_the_location_and_no_further() {
    let text = text();
    let checkpoints = Checkpoints::new(text.len());
    assert_eq!((checkpoints.found.len(), known(&checkpoints)), (text.len() / STEP, 0));
    checkpoints.before(text.as_bytes(), STEP - 1);
    assert_eq!(known(&checkpoints), 0);
    for steps in [1, 4, 2, 7] {
        let filled = known(&checkpoints);
        checkpoints.before(text.as_bytes(), steps * STEP + 5);
        assert_eq!(known(&checkpoints), filled.max(steps));
    }
}

/// The first document stands for one that was made when there was no memory for the checkpoints.
#[test]
fn a_copy_of_a_document_has_checkpoints_of_its_own() {
    let mut document = Document::parse(format!("{text:?}", text = text())).unwrap();
    let steps = document.source.len() / STEP;
    document.checkpoints = Checkpoints::default();
    let copy = document.clone();
    assert_eq!((document.checkpoints.found.len(), copy.checkpoints.found.len()), (0, steps));
    assert_eq!(known(&copy.checkpoints), 0);
}

/// Another thread stores the two numbers of a checkpoint one after the other, so this one can see either of them alone.
#[test]
fn half_a_checkpoint_is_not_known() {
    let text = text();
    let checkpoints = Checkpoints::new(text.len());
    checkpoints.before(text.as_bytes(), text.len());
    checkpoints.found[1].lines.store(0, Ordering::Relaxed);
    checkpoints.found[4].characters.store(0, Ordering::Relaxed);
    assert_eq!(known(&checkpoints), checkpoints.found.len() - 2);
    for (offset, passed) in locations(&text).into_iter().rev() {
        assert_eq!(checkpoints.before(text.as_bytes(), offset), passed, "{offset}");
    }
    assert_eq!(known(&checkpoints), checkpoints.found.len());
}

/// Both threads fill in the same checkpoints, one from the front and one from the back.
#[cfg(feature = "std")]
#[test]
fn threads_that_count_at_the_same_time_get_the_same_locations() {
    let text = text();
    let locations = locations(&text);
    let checkpoints = Checkpoints::new(text.len());
    let start = Barrier::new(2);
    let assert_location = |&(offset, passed): &(usize, Passed)| assert_eq!(checkpoints.before(text.as_bytes(), offset), passed);
    thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            locations.iter().step_by(5).for_each(assert_location);
        });
        start.wait();
        locations.iter().rev().step_by(5).for_each(assert_location);
    });
}

/// A location that is asked for reads only the bytes behind the checkpoint in front of it, so other bytes further in
/// front do not change the answer.
#[test]
fn what_lies_before_a_checkpoint_is_counted_once() {
    let text = "a".repeat(5 * STEP);
    let checkpoints = Checkpoints::new(text.len());
    let passed = checkpoints.before(text.as_bytes(), 3 * STEP);
    let mut changed = text.into_bytes();
    changed[..3 * STEP].fill(b'\n');
    assert_eq!(checkpoints.before(&changed, 3 * STEP), passed);
}

#[test]
fn locations_are_counted_without_memory_for_checkpoints() {
    let text = text();
    let none = Checkpoints::default();
    for (offset, passed) in locations(&text) {
        assert_eq!(none.before(text.as_bytes(), offset), passed);
    }
}
