//! The bytes that give a JSON text its structure.

/// Finds the brackets and what says whether they are in a string.
pub(crate) trait StructureScan: Copy {
    /// Marks these bytes in `block`.
    fn marks_in_64(self, block: &[u8; 64]) -> Marks;
}

/// Which of 64 bytes are of one kind. The first byte has the lowest bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marks {
    /// The quotation marks.
    pub(crate) quotes: u64,
    /// The backslashes.
    pub(crate) backslashes: u64,
    /// `[` and `{`.
    pub(crate) opening: u64,
    /// `]` and `}`.
    pub(crate) closing: u64,
}

impl Marks {
    /// No byte is marked.
    pub(crate) const NONE: Marks = Marks {
        quotes: 0,
        backslashes: 0,
        opening: 0,
        closing: 0,
    };
}
