//! Builds a value from its parts, in the order they have in a text.
//!
//! The parts of a container have to lie next to each other, and nobody knows how many there will be. So they go to the
//! start of the free space of the block, as if there were no other container inside. That's right for most of them, and
//! then they stay there. If another container starts inside, the parts so far move to a stack, and the later ones go
//! there too. When the container ends, they move back into the block as one piece.
//!
//! A part is written once and in the form that it stays in. The key of a member and its value are written as two parts,
//! because [`Member`] has the one right behind the other.

mod copies;
mod first_size;
mod space;
mod stack;
#[cfg(test)]
mod tests;
mod texts;

pub(crate) use crate::value::builder::stack::Room;

use crate::{
    block::{ALIGN, Arena, COUNTS_OWNERS},
    inline_text::Text,
    kind::Container,
    memory::NoMemory,
    number::NumberBuf,
    value::{
        Array,
        Member,
        Object,
        Str,
        Value,
        builder::{
            first_size::first_size,
            stack::{Stack, copy, distance},
        },
        list::{FRONT, Part},
        object::OBJECT_INDEXED_FROM,
        unshared::moved_out,
    },
};
use core::{
    mem::{self, ManuallyDrop},
    ptr::{self, NonNull},
};

/// What the stack has in front of the parts of a container: what the builder knew about the one around it.
#[derive(Clone, Copy)]
#[repr(C)]
struct Frame {
    /// The offset of its first part in the stack, times two, and one more if it's an object.
    start: usize,
    /// The number of bytes of the block that were in use when it started.
    used: usize,
}

const _: () = assert!(
    align_of::<Member>() <= ALIGN && align_of::<Frame>() <= ALIGN,
    "a part is not aligned in a block"
);
const _: () = assert!(
    size_of::<Member>() == size_of::<Str>() + size_of::<Value>(),
    "a value is not right behind its key"
);
const _: () = assert!(
    size_of::<Frame>().is_multiple_of(align_of::<Member>()),
    "a frame leaves the parts behind it unaligned"
);

/// A value that's still being built.
///
/// The calls have to come in the order of a JSON text: in an object each value comes right after its key, a container only ends
/// after a whole member, and nothing is added after a call has failed. Otherwise the bytes of one part would be taken for
/// those of another one. The parser keeps to that, because any fault of the text stops it, and so do the copies, which go
/// through values that are whole.
///
/// The methods fail if there's no memory for what they add. Their last argument is how much of the text has been read,
/// from which the block guesses how much memory the rest needs.
pub(crate) struct ValueBuilder<'r> {
    /// Where the next part goes. It's behind the last part of the innermost container.
    top: *mut u8,
    /// The end of the space there.
    limit: *mut u8,
    /// The first part of the innermost container.
    start: *mut u8,
    /// What the innermost container is. If none is open, that's an array, which never ends.
    container: Container,
    /// Whether the parts of the innermost container are in the block and not in the stack.
    is_in_block: bool,
    /// The number of bytes of the block that were in use when the innermost container started.
    used: usize,
    /// The stack.
    stack: Stack<'r>,
    /// The end of the stack, as long as the parts of the innermost container are in the block.
    rest: *mut u8,
    /// The block.
    arena: Arena,
}

impl<'r> ValueBuilder<'r> {
    /// Creates a builder without a value, for the value of `text`.
    #[inline]
    pub(crate) fn for_text(text: &[u8], room: &'r mut Room) -> ValueBuilder<'r> {
        ValueBuilder::new(Arena::for_text(text.len(), first_size(text)), room)
    }

    /// Creates a builder without a value, for a copy of values that take about `size` bytes.
    #[inline]
    pub(crate) fn for_copy(size: usize, room: &'r mut Room) -> ValueBuilder<'r> {
        ValueBuilder::new(Arena::for_copy(size), room)
    }

    /// Creates a builder without a value, which fills the block of `arena`.
    #[inline]
    fn new(arena: Arena, room: &'r mut Room) -> ValueBuilder<'r> {
        let stack = Stack::new(room);
        ValueBuilder {
            top: stack.base(),
            limit: stack.end(),
            start: stack.base(),
            container: Container::Array,
            is_in_block: false,
            used: 0,
            rest: stack.base(),
            stack,
            arena,
        }
    }

    /// Adds a part behind the last one. It must own nothing.
    #[expect(unsafe_code, reason = "a check of the place would be a second one")]
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    fn append<T>(&mut self, part: T, read: usize) -> Result<(), NoMemory> {
        const { assert!(align_of::<T>() <= align_of::<Member>(), "a part is not aligned behind others") };
        // If there's no memory, the part goes without a drop too, since what it refers to belongs to the block.
        let part = ManuallyDrop::new(part);
        if distance(self.top, self.limit) < size_of::<T>() {
            self.grow(size_of::<T>(), read)?;
        }
        // SAFETY: there's room for the part. `top` is aligned, because it's behind a frame, `FRONT` or a part, and the size
        // of each is a multiple of the largest alignment of a part.
        unsafe { self.top.cast::<ManuallyDrop<T>>().write(part) };
        self.top = self.top.wrapping_add(size_of::<T>());
        Ok(())
    }

    /// Reads what was added at a place.
    ///
    /// # Safety
    ///
    /// That was a `T`, and nobody drops it.
    #[expect(unsafe_code, reason = "parts move without a drop")]
    #[inline]
    unsafe fn read<T>(from: *mut u8) -> T {
        // SAFETY: as the caller promises, and `append` has written it there with the right alignment.
        unsafe { from.cast::<T>().read() }
    }

    /// Adds `null`.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn null(&mut self, read: usize) -> Result<(), NoMemory> {
        self.append(Value::Null, read)
    }

    /// Adds `true` or `false`.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn bool(&mut self, bool: bool, read: usize) -> Result<(), NoMemory> {
        self.append(Value::Bool(bool), read)
    }

    /// Adds a number, whose text the grammar of RFC 8259 section 6 has to have accepted already.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn number(&mut self, text: Text<'_>, read: usize) -> Result<(), NoMemory> {
        let text = self.text(text, read)?;
        self.append(Value::Number(NumberBuf::holding(text)), read)
    }

    /// Adds a string.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn string(&mut self, text: Text<'_>, read: usize) -> Result<(), NoMemory> {
        let text = self.text(text, read)?;
        self.append(Value::String(Str::of_text(text)), read)
    }

    /// Starts a member of the open object with this key.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every part, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn key(&mut self, text: Text<'_>, read: usize) -> Result<(), NoMemory> {
        let text = self.text(text, read)?;
        self.append(Str::of_text(text), read)
    }

    /// Starts an array or an object. Until it ends, everything goes into it.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every container, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn open(&mut self, container: Container, read: usize) -> Result<(), NoMemory> {
        if self.is_in_block {
            self.leave_block()?;
        }
        let start = distance(self.stack.base(), self.start) << 1 | usize::from(self.container == Container::Object);
        self.append(Frame { start, used: self.used }, read)?;
        self.reserve(FRONT, read)?;
        self.rest = self.top;
        self.start = self.arena.start().wrapping_add(FRONT);
        self.top = self.start;
        self.limit = self.arena.end();
        self.container = container;
        self.is_in_block = true;
        self.used = self.arena.used();
        Ok(())
    }

    /// Ends the innermost array or object, and adds it to the container around it. If no container is open, this fails.
    #[expect(unsafe_code, reason = "parts move without a drop")]
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every container, and a call would spill its registers"
    )]
    #[inline(always)]
    pub(crate) fn close(&mut self, read: usize) -> Result<(), NoMemory> {
        let length = distance(self.start, self.top);
        let (items, behind_frame) = if self.is_in_block {
            if self.arena.fit(FRONT + length, read) {
                self.start = self.arena.start().wrapping_add(FRONT);
            }
            (self.start, self.rest)
        } else {
            self.innermost().ok_or(NoMemory)?;
            self.reserve(FRONT + length, read)?;
            let items = self.arena.start().wrapping_add(FRONT);
            // SAFETY: the parts were written by `append`, and the free space has room for them.
            unsafe { copy(self.start, items, length) };
            (items, self.start)
        };
        let value = if length == 0 {
            match self.container {
                Container::Array => Value::Array(Array::new()),
                Container::Object => Value::Object(Object::new()),
            }
        } else {
            self.arena.take_start(FRONT + length);
            self.finished(items, length, read)?
        };
        let frame = behind_frame.wrapping_sub(size_of::<Frame>());
        // SAFETY: a container is open, so `open` has written a frame in front of its parts.
        let Frame { start, used } = unsafe { ValueBuilder::read(frame) };
        self.start = self.stack.base().wrapping_add(start >> 1);
        self.container = if start & 1 == 1 { Container::Object } else { Container::Array };
        self.used = used;
        self.top = frame;
        self.limit = self.stack.end();
        self.is_in_block = false;
        self.append(value, read)
    }

    /// Returns the innermost container, whose parts are the `length` bytes at `items`. They are in the block for good.
    #[expect(unsafe_code, reason = "a list refers to its parts by address")]
    #[expect(
        clippy::inline_always,
        reason = "the loop of the parser runs this for every container, and a call would spill its registers"
    )]
    #[inline(always)]
    fn finished(&mut self, items: *mut u8, length: usize, read: usize) -> Result<Value, NoMemory> {
        let block = self.arena.block().ok_or(NoMemory)?;
        let size: *mut usize = items.wrapping_sub(FRONT).cast();
        // SAFETY: `open` and `close` leave that many bytes free in front of the parts, and they are aligned.
        unsafe { size.write(self.arena.used() - self.used) };
        let items = NonNull::new(items).ok_or(NoMemory)?;
        Ok(match self.container {
            // SAFETY: with the calls in order, which is up to whoever has the builder, `append` has written that many items there.
            // They own nothing, and the size is in front of them. The array goes into a list of the block, or it's the whole
            // value, and then `finish` makes it an owner.
            Container::Array => Value::Array(unsafe { Array::frozen(items.cast(), length / size_of::<Value>(), block) }),
            Container::Object => {
                let count = length / size_of::<Member>();
                let slot = if count < OBJECT_INDEXED_FROM {
                    ptr::null_mut()
                } else {
                    self.arena.add_slot(self.waiting(), read)?
                };
                // SAFETY: as for an array, and a key and the value behind it are a member. The slot is in the same block.
                Value::Object(unsafe { Object::frozen(items.cast(), count, block, slot) })
            }
        })
    }

    /// Returns the kind of the innermost open container, or `None` if no container is open.
    #[inline]
    pub(crate) fn innermost(&self) -> Option<Container> {
        // There's a frame in front of the parts of every open container.
        (self.is_in_block || self.start != self.stack.base()).then_some(self.container)
    }

    /// Returns the finished value, or `None` if there isn't one. Where a block can't count its owners, that's also so if there's
    /// no memory for the value outside of it.
    #[expect(unsafe_code, reason = "the value is in the stack")]
    pub(crate) fn finish(mut self) -> Option<Value> {
        if self.innermost().is_some() || self.top == self.stack.base() {
            return None;
        }
        // SAFETY: without an open container, all that's in the stack is values. This is the first one, and nothing drops the
        // stack.
        let value: Value = unsafe { ValueBuilder::read(self.stack.base()) };
        if !COUNTS_OWNERS {
            // SAFETY: the block of the arena has all lists and long texts of the value, which are no owners, and it goes with
            // `self`.
            return unsafe { moved_out(value) }.ok();
        }
        if value.owners() > 0 {
            // The value is the owner that the arena hands over.
            mem::replace(&mut self.arena, Arena::for_copy(0)).finish();
        }
        Some(value)
    }
}
