//! The parsers behind one interface.

use crate::{difference::Departure, event::Reading, layout::Layout, reference::Fault};

pub mod jstrict;
pub mod jstrict_0_16;
pub mod serde_json;
pub mod simd_json;
#[cfg(all(target_endian = "little", target_pointer_width = "64"))]
pub mod sonic_rs;

/// A JSON parser.
#[derive(Clone, Copy, Debug)]
pub struct Parser {
    /// The name of the crate.
    pub name: &'static str,
    /// Reads a text, or refuses it with `None`.
    pub read: fn(&[u8]) -> Option<Reading>,
    /// Why it refuses a text, in the terms of the reference. `None` if it reads the text or has other terms.
    pub fault: fn(&[u8]) -> Option<Fault>,
    /// Reads a text and writes its value again. `None` if it refuses the text, or has lost something that the text says.
    pub write: fn(&[u8], Layout) -> Option<String>,
    /// What it promises to keep.
    pub keeps: Keeps,
    /// Where it is known to differ from the reference.
    pub departures: &'static [Departure],
}

/// What a parser keeps of a text that it accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    /// The value, with numbers that may be rounded or written in another way. It may tell no places and write nothing,
    /// and only what it does tell is compared.
    Value,
    /// Everything: the text of each number, each member in its order, and the place of each value and key. It can write
    /// all of it, so an answer that is missing is a difference too.
    Everything,
}

/// All of them.
pub const PARSERS: &[Parser] = &[
    jstrict::PARSER,
    jstrict_0_16::PARSER,
    serde_json::PARSER,
    simd_json::PARSER,
    #[cfg(all(target_endian = "little", target_pointer_width = "64"))]
    sonic_rs::PARSER,
];
