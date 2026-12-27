//! Where a [`Reader`](crate::Reader) is in its text.
//!
//! The state has offsets and no places, because the copy of the text that the tokens are read from moves with the
//! reader. Each step makes a place from the offset and gives an offset back.
//!
//! `step` is what moves it.

#![expect(clippy::inline_always, reason = "a step is called for each token, so it is one function")]

mod step;

pub(super) use crate::parse::reader::state::step::{Step, Strings};

use crate::{
    document::Decoded,
    kind::Container,
    memory::{self, NoMemory},
    parse::{
        ParseError,
        fault::{Fault, FaultKind},
        limits::{DuplicateKeys, Limits},
        reader::{
            names::Names,
            pass::{Pass, Passed},
            stop::Stop,
            text::ReaderText,
        },
    },
    scan::at_best_level,
    span::Span,
};
use alloc::vec::Vec;
use core::mem;

/// What comes next in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The value of the whole text.
    Text,
    /// The end of the text.
    End,
    /// The first item of the innermost container, or its end.
    FirstItem,
    /// A comma and another item, or the end of the innermost container.
    BehindItem,
    /// The first key of the innermost container, or its end.
    FirstKey,
    /// The colon and the value of a member.
    Value,
    /// A comma and another key, or the end of the innermost container.
    BehindMember,
    /// Nothing, because the text has ended or something has stopped the reader.
    Nothing,
}

/// An array or an object that the reader is inside of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Open {
    /// Which of the two it is.
    pub(super) container: Container,
    /// The offset of its bracket.
    pub(super) start: usize,
    /// How many items or members it has so far, the current one included.
    pub(super) children: u32,
    /// The offset of the last key, if it's an object that has one.
    pub(super) key: usize,
}

/// Where a reader is.
///
/// Everything in here changes only when a token is complete. So after an error it still says where the last token is.
pub(super) struct State<'a> {
    /// The bytes of the last token. The next one comes after them.
    last: Span,
    /// The offset of the value that the last token starts, ends or is. It means nothing if that value comes next.
    value: usize,
    /// How many more values the text can have.
    values: usize,
    /// How many more levels the text can have.
    levels: usize,
    /// What the text is refused for besides a fault.
    limits: Limits,
    /// The innermost container around the next token. It means nothing if there's none.
    inner: Open,
    /// What was in `inner` when each open container was entered, outermost first. So the first one means nothing.
    outer: Vec<Open>,
    /// What comes next.
    next: Next,
    /// The keys of the open objects, if a duplicate one is an error.
    names: Option<Names<'a>>,
    /// The buffer that strings with an escape are decoded in.
    decoded: Decoded,
    /// What has stopped the reader.
    error: Option<ParseError>,
}

impl<'a> State<'a> {
    /// Starts in front of a text that is read with `limits`.
    pub(super) fn new(limits: Limits) -> State<'a> {
        State {
            last: Span::new(0, 0),
            value: 0,
            values: limits.max_values.unwrap_or(usize::MAX),
            levels: limits.max_depth.unwrap_or(usize::MAX),
            limits,
            inner: Open {
                container: Container::Array,
                start: 0,
                children: 0,
                key: 0,
            },
            outer: Vec::new(),
            next: Next::Text,
            names: (limits.duplicate_keys == DuplicateKeys::Reject).then(Names::default),
            decoded: Decoded::default(),
            error: None,
        }
    }

    /// Returns the bytes of the last token.
    pub(super) fn last(&self) -> Span {
        self.last
    }

    /// Returns how many containers are open.
    pub(super) fn open_containers(&self) -> usize {
        self.outer.len()
    }

    /// Returns the open containers, outermost first.
    pub(super) fn open(&self) -> impl Iterator<Item = &Open> {
        self.outer.iter().skip(1).chain(self.innermost())
    }

    /// Returns the innermost open container.
    fn innermost(&self) -> Option<&Open> {
        (!self.outer.is_empty()).then_some(&self.inner)
    }

    /// Returns the offset of the value that the last token belongs to, or `None` if that value comes next.
    pub(super) fn value(&self) -> Option<usize> {
        (!matches!(self.next, Next::Text | Next::Value)).then_some(self.value)
    }

    /// Whether nothing has been read yet.
    pub(super) fn is_in_front(&self) -> bool {
        self.next == Next::Text
    }

    /// Whether the last token has opened a container that isn't closed yet.
    pub(super) fn has_opened(&self) -> bool {
        matches!(self.next, Next::FirstItem | Next::FirstKey)
    }

    /// Returns what has stopped the reader.
    pub(super) fn error(&self) -> Option<&ParseError> {
        self.error.as_ref()
    }

    /// Notes that the last token is a whole value, which starts at `start`, and that `behind` comes next.
    #[inline(always)]
    fn pass_value(&mut self, start: usize, behind: Next) {
        self.count_item(behind);
        self.value = start;
        self.next = behind;
    }

    /// Notes that the innermost container has one more item, if that's what `behind` comes after. An object counts a
    /// member with its key.
    #[inline(always)]
    fn count_item(&mut self, behind: Next) {
        self.inner.children += u32::from(behind == Next::BehindItem);
    }

    /// Passes over the container that the last token has opened, if nothing in there needs a look of its own. Returns
    /// whether it has. If it hasn't, nothing has changed.
    pub(super) fn pass(&mut self, text: &ReaderText<'a>) -> bool {
        if self.names.is_some() {
            return false;
        }
        let container = Pass {
            text: &text.lend(),
            start: self.last.start(),
            levels: self.levels.saturating_add(1),
            values: self.values.saturating_add(1),
        };
        let Some(Passed { end, values }) = at_best_level(container) else {
            return false;
        };
        self.values = values;
        self.close(end);
        true
    }

    /// Counts a value that starts at `start`. Fails if it's one too many.
    #[inline(always)]
    fn count(&mut self, start: usize) -> Result<(), Fault> {
        self.values = self.values.checked_sub(1).ok_or(Fault::new(FaultKind::ValueLimit, start))?;
        Ok(())
    }

    /// Enters the `container` whose bracket is at `start`, and `behind` comes next once it's closed. Fails if it's one
    /// value or one level too many, or if there's no memory for it.
    #[inline(always)]
    fn enter(&mut self, container: Container, start: usize, behind: Next) -> Result<(), Fault> {
        self.count(start)?;
        self.levels = self.levels.checked_sub(1).ok_or(Fault::new(FaultKind::DepthLimit, start))?;
        memory::make_room(&mut self.outer).map_err(|NoMemory| Fault::new(FaultKind::NoMemory, start))?;
        if container == Container::Object
            && let Some(names) = &mut self.names
        {
            names.open().map_err(|NoMemory| Fault::new(FaultKind::NoMemory, start))?;
        }
        self.count_item(behind);
        let inner = Open {
            container,
            start,
            children: 0,
            key: start,
        };
        self.outer.push(mem::replace(&mut self.inner, inner));
        self.last = Span::new(start, start + 1);
        self.value = start;
        self.next = match container {
            Container::Array => Next::FirstItem,
            Container::Object => Next::FirstKey,
        };
        Ok(())
    }

    /// Leaves the innermost container, whose closing bracket ends at `end`, and returns which of the two it was.
    #[inline(always)]
    fn close(&mut self, end: usize) -> Container {
        let Open { container, start, .. } = self.inner;
        self.inner = self.outer.pop().unwrap_or(self.inner);
        self.next = match self.inner.container {
            _ if self.outer.is_empty() => Next::End,
            Container::Array => Next::BehindItem,
            Container::Object => Next::BehindMember,
        };
        self.levels += 1;
        self.last = Span::new(end - 1, end);
        self.value = start;
        if container == Container::Object
            && let Some(names) = &mut self.names
        {
            names.close();
        }
        container
    }

    /// Stops the reader for good and returns the error, which stays in the state.
    #[cold]
    #[inline(never)]
    fn stop(&mut self, text: &ReaderText<'a>, stop: Stop) -> ParseError {
        let error = stop.into_error(text, self.limits, self.innermost());
        self.error = Some(error.clone());
        self.next = Next::Nothing;
        error
    }
}
