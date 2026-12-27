//! How deep serde may go.
//!
//! Every level of nesting that goes through serde is a call inside a call. So whatever takes the levels one by one
//! counts them, and stops with an error before the stack runs out.
//!
//! An option and a newtype struct are calls too, but they aren't levels of JSON. They have their own count, so a node
//! that holds an optional node can still nest as deep as an array. That count continues through the containers. If it
//! restarted in each one, the two together could reach the product of both limits.

use core::fmt;

/// How many containers serde goes through inside each other. With structs inside structs, that takes about 500 KB of
/// stack in a debug build and 100 KB in a release build, and a thread has 2 MiB.
const LEVELS: u8 = 128;

/// How many options and newtype structs can be around a part of a type, counted over all of its containers. That's four
/// for each level. They take up to 400 KB of stack in a debug build.
const WRAPPERS_OF_A_TYPE: u16 = 512;

/// How many options and newtype structs can be around a part of a value that another format reads. The calls of that
/// format are on the stack as well, and some of them take 4 KB for an option in a debug build.
const WRAPPERS_OF_A_VALUE: u16 = 128;

/// What is around the part that serde is at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Depth {
    /// The number of containers, at most [`LEVELS`].
    levels: u8,
    /// The number of options and newtype structs, counted over all containers.
    wrappers: u16,
    /// The limit for `wrappers`.
    most_wrappers: u16,
}

impl Depth {
    /// The outermost part of a Rust type.
    pub(super) const fn of_a_type() -> Depth {
        Depth::outermost(WRAPPERS_OF_A_TYPE)
    }

    /// The outermost part of a value that goes to another format or comes from one.
    pub(super) const fn of_a_value() -> Depth {
        Depth::outermost(WRAPPERS_OF_A_VALUE)
    }

    /// A part with nothing around it.
    const fn outermost(most_wrappers: u16) -> Depth {
        Depth {
            levels: 0,
            wrappers: 0,
            most_wrappers,
        }
    }

    /// Returns the depth of the items or members of a container at this depth.
    pub(super) fn deeper(self) -> Result<Depth, TooDeep> {
        if self.levels == LEVELS {
            return Err(TooDeep::Levels);
        }
        let levels = self.levels + 1;
        Ok(Depth { levels, ..self })
    }

    /// Returns the depth of what is inside an option or a newtype struct at this depth.
    pub(super) fn wrapped(self) -> Result<Depth, TooDeep> {
        if self.wrappers == self.most_wrappers {
            return Err(TooDeep::Wrappers { most: self.most_wrappers });
        }
        let wrappers = self.wrappers + 1;
        Ok(Depth { wrappers, ..self })
    }
}

/// Too much is around a part.
#[derive(Debug)]
pub(super) enum TooDeep {
    /// More than [`LEVELS`] containers.
    Levels,
    /// Too many options and newtype structs.
    Wrappers {
        /// The limit.
        most: u16,
    },
}

impl fmt::Display for TooDeep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TooDeep::Levels => write!(f, "nested deeper than {LEVELS} levels, which is the limit for a type and for another format"),
            TooDeep::Wrappers { most } => write!(f, "more than {most} options and newtype structs around a value, counted over all its levels"),
        }
    }
}
