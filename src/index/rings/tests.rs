//! Tests of the rings on their own.

use crate::index::{
    rings::{Rings, join, members, number},
    tests::{LEN, lists},
};
use alloc::vec::Vec;

impl Rings {
    /// Checks that the rings `open` and the closed ones have every number once, and that each member is in one open ring.
    pub(in crate::index) fn assert_complete(&self, open: impl Iterator<Item = u32>) {
        let open: Vec<u32> = open.collect();
        let mut rings = [open.as_slice(), &self.closed].concat();
        rings.sort_unstable();
        assert!(
            rings.iter().copied().eq((0..).take(self.lasts.len())),
            "{rings:?} of {len}",
            len = self.lasts.len()
        );
        let mut inside: Vec<u32> = open.iter().flat_map(|&ring| members(&self.next, self.lasts[ring as usize])).collect();
        inside.sort_unstable();
        assert!(
            inside.iter().copied().eq((0..).take(self.next.len())),
            "{inside:?} of {len}",
            len = self.next.len()
        );
    }
}

#[test]
fn two_rings_become_one_in_order() {
    // Each member is in the left ring, in the right one, or in neither, which is a ring of its own.
    for sides in lists(LEN) {
        let on = |side: &str| -> Vec<u32> { (0..).zip(&sides).filter(|(_, known)| **known == side).map(|(number, _)| number).collect() };
        let (left, right) = (on("a"), on("b"));
        let (Some(&last_left), Some(&last_right)) = (left.last(), right.last()) else {
            continue;
        };
        let mut next: Vec<u32> = (0..).take(sides.len()).collect();
        for side in [&left, &right] {
            for (from, to) in side.iter().zip(side.iter().cycle().skip(1)) {
                next[*from as usize] = *to;
            }
        }
        let last = join(&mut next, last_left, last_right);
        let both: Vec<u32> = (0..).zip(&sides).filter(|(_, side)| **side != "c").map(|(number, _)| number).collect();
        assert_eq!(members(&next, last).collect::<Vec<_>>(), both, "{sides:?}");
        assert_eq!(Some(&last), both.last());
    }
}

#[test]
fn a_ring_gets_the_number_of_a_closed_one() {
    let mut rings = Rings::with_room(2).unwrap();
    let first = rings.push();
    let second = rings.push();
    assert_eq!([rings.open(first), rings.open(second)], [0, 1]);
    assert_eq!(rings.close(0), Some(first));
    assert_eq!(rings.open(first), 0);
    rings.assert_complete([0, 1].into_iter());
}

#[test]
fn the_last_number_is_below_the_greatest_u32() {
    assert_eq!(number(u32::MAX as usize - 1), u32::MAX - 1);
}

#[test]
#[should_panic(expected = "an object holds at most 4294967295 members")]
fn a_member_past_the_limit_has_no_number() {
    number(u32::MAX as usize);
}
