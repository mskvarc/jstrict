//! What every release of 1.x keeps, one module for each subject.
//!
//! A change to what an existing test here asks for is a 2.0. A release may add tests. The workflow `frozen.yaml` compares this
//! directory with the last release, fails if a line was changed or removed, and runs the tests as that release had them.

mod bounds_and_constants;
mod canonical_form;
mod equality;
mod errors;
mod expressions;
mod limits;
mod literals;
mod lookups;
mod members_and_items;
mod numbers;
mod parsing;
mod raw_values;
#[cfg(feature = "serde")]
mod through_serde;
mod writing;
