//! Random changes of values that share memory, against a model. `PROPTEST_CASES` sets the number of runs.

use jstrict_oracles::{edits::run, pairs::Random};
use proptest::test_runner::Config;

#[test]
fn every_change_does_what_it_does_to_a_plain_list() {
    for seed in 0..Config::default().cases {
        let mut random = Random::new(seed.into());
        run(100, |bound| random.below(bound));
    }
}
