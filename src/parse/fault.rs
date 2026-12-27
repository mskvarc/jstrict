//! Why the parser core stops, before that becomes an error with a line and a column.

use crate::parse::{build::Refusal, expected::Expected};

/// The first fault of a text.
///
/// It fits into two registers, because every function of the parser core can return one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fault {
    /// What is wrong.
    pub(super) kind: FaultKind,
    /// The byte at which the fault starts. For an escape that's its backslash, and for half a surrogate pair it's the
    /// backslash of the first escape. For a text that ends too early it's the length of the text.
    pub(super) offset: usize,
}

/// What is wrong with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FaultKind {
    /// It ends where more has to follow.
    End(Expected),
    /// It has a character that the grammar doesn't allow there.
    Character(Expected),
    /// It has bytes that aren't UTF-8.
    InvalidUtf8,
    /// A backslash doesn't start a valid escape.
    InvalidEscape,
    /// An escape is one half of a surrogate pair, and the other half isn't next to it.
    LoneSurrogate,
    /// It opens a container inside as many others as the caller allows.
    DepthLimit,
    /// It has another value after as many as the caller allows.
    ValueLimit,
    /// It's too long for the offsets that a node stores.
    TooLarge,
    /// There's no memory for the text, or for what is built from it.
    NoMemory,
}

impl Fault {
    /// Creates the fault `kind` at `offset`.
    pub(super) fn new(kind: FaultKind, offset: usize) -> Fault {
        Fault { kind, offset }
    }

    /// Whether the text only ends too early.
    pub(super) fn is_end(self) -> bool {
        matches!(self.kind, FaultKind::End(_))
    }

    /// Returns the fault of a text whose value at `offset` was refused.
    #[cold]
    #[inline(never)]
    pub(super) fn refused(refusal: Refusal, offset: usize) -> Fault {
        let kind = match refusal {
            Refusal::NoMemory => FaultKind::NoMemory,
            Refusal::DepthLimit => FaultKind::DepthLimit,
            Refusal::ValueLimit => FaultKind::ValueLimit,
        };
        Fault::new(kind, offset)
    }

    /// Returns the fault of a text for which memory ran out at `offset`.
    #[cold]
    #[inline(never)]
    pub(super) fn no_memory(offset: usize) -> Fault {
        Fault::new(FaultKind::NoMemory, offset)
    }
}
