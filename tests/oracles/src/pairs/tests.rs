//! How often the pairs are what they are for.

use super::{KEYS, LEAVES, Random, pair};
use crate::{
    equality::{equal, equal_texts},
    event::repeats_a_key,
    reference::read,
};

#[test]
fn only_the_spellings_of_one_line_are_equal() {
    for lines in [&LEAVES[..], &KEYS[..]] {
        for (left, lefts) in lines.iter().enumerate() {
            for (right, rights) in lines.iter().enumerate() {
                for (one, other) in lefts.iter().flat_map(|one| rights.iter().map(move |other| (one, other))) {
                    assert_eq!(equal_texts(one.as_bytes(), other.as_bytes()), Some(left == right), "{one} and {other}");
                }
            }
        }
    }
}

#[test]
fn equal_and_different_values_and_duplicate_keys_are_all_common() {
    let mut random = Random::new(1);
    let (mut equals, mut repeating, mut hard) = (0, 0, 0);
    let pairs = 3_000;
    for _ in 0..pairs {
        let (left, right) = pair(&mut |bound| random.below(bound));
        let (left, right) = (read(left.as_bytes()).unwrap().events, read(right.as_bytes()).unwrap().events);
        let is_equal = equal(&left, &right).unwrap();
        let repeats = repeats_a_key(&left) && repeats_a_key(&right);
        equals += usize::from(is_equal);
        repeating += usize::from(repeats);
        hard += usize::from(repeats && !is_equal);
    }
    assert!(equals > pairs / 4 && pairs - equals > pairs / 8, "{equals} of {pairs} are equal");
    assert!(
        repeating > pairs / 8 && hard > pairs / 50,
        "{repeating} repeat a key, and {hard} of them differ"
    );
}
