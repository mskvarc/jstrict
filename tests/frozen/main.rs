//! What every release of 1.x keeps, one module for each subject.
//!
//! A change to what an existing test here asks for is a 2.0. A release may add tests. The workflow `frozen.yaml` compares this
//! directory with the last release, fails if a line was changed or removed, and runs the tests as that release had them.

mod bounds_and_constants;
mod canonical_form;
#[cfg(feature = "std")]
mod canonical_output;
mod equality;
mod errors;
mod expressions;
mod limits;
mod lines;
mod literals;
mod lookups;
mod members_and_items;
mod merge_patches;
mod numbers;
mod parsing;
mod pointers;
mod raw_values;
mod raw_views;
#[cfg(feature = "serde")]
mod raw_writing;
mod reading_tokens;
mod redacted_errors;
#[cfg(feature = "serde")]
mod rounded_numbers;
#[cfg(feature = "serde")]
mod rounding_on_request;
#[cfg(feature = "serde")]
mod seeds;
#[cfg(feature = "serde")]
mod through_serde;
#[cfg(feature = "serde")]
mod wrapped_deserializer;
mod writing;
