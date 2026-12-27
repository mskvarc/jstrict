//! How much memory the crate takes, and what happens when there is not enough of it.

mod allocator;
mod building;
mod numbers;
mod parsing;
// `write_to` writes to an `io::Write`, which needs `std`.
#[cfg(feature = "std")]
mod writing;
