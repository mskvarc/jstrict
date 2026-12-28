//! What gets built from a text while the parser reads it.
//!
//! The parser hands each value and each key to a [`Build`] as soon as it has read it. `table` writes the nodes of a
//! document that way, `value` builds a value directly, and `check` keeps nothing. If the caller sets a limit, `limited`
//! sits in front of `table` or `value`.

mod check;
mod limited;
mod table;
mod value;

pub(super) use crate::parse::build::{
    check::Check,
    limited::{CountValues, Limited, Uncounted, ValuesLeft},
    value::ValueOfText,
};

use crate::{document::Decoded, inline_text::Text, kind::Container, memory::NoMemory};

/// Something that's built from a text while the parser reads it.
///
/// It receives every value and every key in the order of the text, each with its range. The range of a string or a key
/// includes the quotation marks. There's a function for each kind of value, so an implementation doesn't have to find
/// out again what the parser already knows. All of them fail if there's no memory for what they add.
pub(super) trait Build {
    /// Announces a value before the parser reads it. Fails if the caller allows no more values. In that case it doesn't
    /// matter what is wrong inside the value.
    #[inline]
    fn start_value(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    /// Adds `null`.
    fn null(&mut self, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds `true` or `false`.
    fn bool(&mut self, bool: bool, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a number, whose text is `text`.
    fn number(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a string without an escape. `text` is what is between its quotation marks.
    fn string(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a string with an escape. Its decoded form is number `decoded` among the decoded strings.
    fn escaped_string(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a key without an escape. `text` is what is between its quotation marks.
    fn key(&mut self, text: Text<'_>, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a key with an escape. Its decoded form is number `decoded` among the decoded strings.
    fn escaped_key(&mut self, decoded: u32, start: usize, end: usize) -> Result<(), NoMemory>;

    /// Adds a container whose bracket is at `start` to `innermost`, and has `innermost` [`enter`](Innermost::enter) it.
    fn open(&mut self, innermost: &mut Innermost, container: Container, start: usize) -> Result<(), Refusal>;

    /// Ends `innermost` at `end`, the offset after its bracket, and has it [`enter`](Innermost::enter) the container
    /// around it again. If no container is open, there's nothing to end.
    fn close(&mut self, innermost: &mut Innermost, end: usize) -> Result<(), NoMemory>;

    /// Takes out the list that strings with an escape are decoded into, or returns `None` if nobody needs them. Then
    /// their number is 0. Otherwise the parser puts the list back with [`put_decoded`](Build::put_decoded).
    ///
    /// The decoder isn't inlined, and a reference to a part of the builder would keep the compiler from holding the
    /// others in registers.
    fn take_decoded(&mut self) -> Option<Decoded>;

    /// Puts back the list that strings with an escape are decoded into.
    fn put_decoded(&mut self, decoded: Decoded);
}

/// Why a [`Build`] refuses a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// There's no memory for it.
    NoMemory,
    /// It's a container inside as many others as the caller allows.
    DepthLimit,
    /// It comes after as many values as the caller allows.
    ValueLimit,
}

impl From<NoMemory> for Refusal {
    #[inline]
    fn from(_: NoMemory) -> Refusal {
        Refusal::NoMemory
    }
}

/// The innermost open container, or the text itself.
///
/// It belongs to the parser and not to the [`Build`]. The compiler only keeps a value in registers if no reference to
/// it leaves the loop, and a list that grows takes such a reference.
pub(super) struct Innermost {
    /// How a [`Build`] identifies it. The parser only carries it along, in a register if one is free.
    mark: u32,
    /// The number of children it has so far.
    children: u32,
    /// What kind of container it is, or `None` for the text itself.
    container: Option<Container>,
}

impl Innermost {
    /// The state when no container is open.
    pub(super) const TEXT: Innermost = Innermost {
        mark: u32::MAX,
        children: 0,
        container: None,
    };

    /// Returns what kind of container it is, or `None` if no container is open.
    #[inline]
    pub(super) fn container(&self) -> Option<Container> {
        self.container
    }

    /// Returns the number of children it has so far.
    #[inline]
    pub(super) fn children(&self) -> u32 {
        self.children
    }

    /// Counts one more child of the container.
    #[inline]
    pub(super) fn count_child(&mut self) {
        self.children += 1;
    }

    /// Moves into a container that has no children yet, or back to one that already has `children`.
    ///
    /// Every [`Build`] calls this when a container opens and when one closes. Otherwise the parser would keep reading
    /// by the rules of the container it was in before.
    #[inline]
    fn enter(&mut self, container: Option<Container>, children: u32) {
        self.children = children;
        self.container = container;
    }
}
