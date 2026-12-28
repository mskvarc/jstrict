//! Why the parser core stops, before that becomes an error with a line and a column.

use crate::parse::{build::Refusal, expected::Expected};
use core::cell::Cell;

/// The first fault of a text.
///
/// The parser core doesn't return it but leaves it in a [`FirstFault`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    /// What is wrong.
    pub(super) kind: FaultKind,
    /// The byte at which the fault starts. For an escape that's its backslash, and for half a surrogate pair it's the
    /// backslash of the first escape. For a text that ends too early it's the length of the text.
    pub(super) offset: usize,
}

/// Where the parser core leaves the fault that it stops at.
///
/// Every function of the core can find one, and most of them return a place in the text otherwise. A fault in the same
/// `Result` would make it too large for the registers. So they return [`Stopped`], which has no size.
#[derive(Default)]
pub(super) struct FirstFault(Cell<Option<Fault>>);

/// The parser core has stopped at a fault, which is in the [`FirstFault`]. Only [`FirstFault::stop`] creates one.
#[derive(Debug)]
pub(super) struct Stopped(());

impl FirstFault {
    /// Stops at `fault`.
    #[cold]
    #[inline(never)]
    pub(super) fn stop(&self, fault: Fault) -> Stopped {
        self.0.set(Some(fault));
        Stopped(())
    }

    /// Returns the fault that the parser has stopped at.
    #[cold]
    pub(super) fn found(&self, _: Stopped) -> Fault {
        let fault = self.0.get();
        debug_assert!(fault.is_some(), "whoever stops leaves a fault");
        fault.unwrap_or(Fault::new(FaultKind::NoMemory, 0))
    }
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
