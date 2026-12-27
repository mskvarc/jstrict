//! jstrict and `serde_json` on the same types and the same inputs.
//!
//! `reading` reads every text of a list into every type of another one, and each difference has to have a known reason, which
//! has a test of its own. `writing` does the way back.

mod reading;
mod writing;

use serde_json::Number;

/// Whether this build of `serde_json` has the feature `float_roundtrip`.
fn has_float_roundtrip() -> bool {
    serde_json::from_str::<f32>("1e39").is_err()
}

/// Whether this build of `serde_json` has the feature `arbitrary_precision`.
fn has_arbitrary_precision() -> bool {
    serde_json::from_str::<Number>("1.50").unwrap().to_string().len() == 4
}
