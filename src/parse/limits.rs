//! What the parser refuses in addition to what the grammar does.

/// If the caller limits the depth or the values, the nodes only get space up front for this many bytes of text.
const LIMITED: usize = 4096;

/// The limits of one parse.
#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    /// The most bytes that a text may have. A node stores its offsets in this type.
    pub(super) longest: u32,
    /// The most arrays and objects that may be open at once, or `None` for any number.
    pub(super) max_depth: Option<usize>,
    /// The most values that the text may have, or `None` for any number.
    pub(super) max_values: Option<usize>,
    /// What happens to a duplicate key.
    pub(super) duplicate_keys: DuplicateKeys,
}

/// What the parser does with a duplicate key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DuplicateKeys {
    /// It's kept.
    #[default]
    Keep,
    /// It's an error.
    Reject,
}

impl Limits {
    /// The limits that every parse has. A node stores offsets of 32 bits, and RFC 8259 doesn't ask for any other limit.
    pub(super) const NONE: Limits = Limits {
        longest: u32::MAX,
        max_depth: None,
        max_values: None,
        duplicate_keys: DuplicateKeys::Keep,
    };

    /// Whether the parser has to count what it reads. Such a parse can stop early, so it doesn't reserve space for a
    /// whole text up front.
    pub(super) fn need_counting(self) -> bool {
        self.max_depth.is_some() || self.max_values.is_some()
    }

    /// Returns the length that a text of `length` bytes is expected to be read up to.
    pub(super) fn expected_length(self, length: usize) -> usize {
        if self.need_counting() { length.min(LIMITED) } else { length }
    }

    /// Whether the caller refuses something that only the nodes of the text can show.
    pub(super) fn need_nodes(self) -> bool {
        self.duplicate_keys == DuplicateKeys::Reject
    }
}
