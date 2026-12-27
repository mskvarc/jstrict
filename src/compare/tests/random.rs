//! The walks against each other on pairs of values that are close to each other. `PROPTEST_CASES` sets the number of pairs, of
//! which there are ten times as many.

use crate::{
    compare::{
        classes,
        lockstep::Rule,
        nodes,
        tests::{compare, size, walk},
    },
    document::Document,
    value::Value,
};
use core::hash::BuildHasher;
use foldhash::quality::RandomState;
use jstrict_oracles::pairs::{Random, pair};
use proptest::test_runner::Config;

#[test]
fn every_walk_gives_one_answer_and_equal_values_have_one_hash() {
    let (mut random, hasher) = (Random::new(10), RandomState::default());
    let pairs = Config::default().cases * 10;
    let mut counts = [0_u32; 5];
    for _ in 0..pairs {
        let (left, right) = pair(&mut |bound| random.below(bound));
        let (are_equal, handed) = compare(&left, &right);
        let documents = (Document::parse(&left).unwrap(), Document::parse(&right).unwrap());
        let roots = (documents.0.root(), documents.1.root());
        assert_eq!(walk(roots.0, roots.1), (are_equal, handed.clone()), "{left} == {right}");
        assert_eq!(classes::are_equal(roots.0, roots.1), are_equal, "{left} == {right}");
        assert_eq!(documents.0 == documents.1, are_equal, "{left} == {right}");
        assert!(handed.iter().sum::<usize>() <= size(roots.0), "{left} == {right} hands {handed:?} over");
        let have_same_nodes = nodes::are_same(roots.0, roots.1, Rule::Meaning);
        assert!(are_equal || !have_same_nodes, "{left} == {right}");
        if are_equal {
            let other = Value::parse(&right).unwrap();
            assert_eq!(hasher.hash_one(roots.0), hasher.hash_one(&other), "{left} and {right}");
        }
        let was_handed = !handed.is_empty();
        let seen = [
            are_equal && was_handed,
            are_equal && !was_handed,
            !are_equal && was_handed,
            !are_equal && !was_handed,
            have_same_nodes,
        ];
        for (count, seen) in counts.iter_mut().zip(seen) {
            *count += u32::from(seen);
        }
    }
    assert!(counts.iter().all(|count| *count > pairs / 20), "{counts:?} of {pairs}");
}
