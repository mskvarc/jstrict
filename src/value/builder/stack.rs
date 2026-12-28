//! The space for what waits while a value is built.

use crate::{block::ALIGN, memory::NoMemory};
use alloc::alloc::{alloc, dealloc};
use core::{
    alloc::Layout,
    marker::PhantomData,
    mem::MaybeUninit,
    ptr::{self, NonNull},
};

/// The number of words in a [`Room`].
const WORDS: usize = 512;

/// The space that the stack starts in, so that a small text needs no allocation for it.
pub(crate) struct Room([MaybeUninit<u64>; WORDS]);

impl Room {
    /// Creates the space. Nothing is written to it.
    #[inline]
    pub(crate) fn new() -> Room {
        Room([const { MaybeUninit::uninit() }; WORDS])
    }
}

/// Space for the parts of open containers. What is in it is up to the builder, and never dropped here.
pub(super) struct Stack<'r> {
    /// The start of the space.
    base: *mut u8,
    /// The end of the space.
    end: *mut u8,
    /// Whether the stack has outgrown the space it started in.
    is_allocated: bool,
    /// Borrows the space that it starts in.
    room: PhantomData<&'r mut Room>,
}

impl<'r> Stack<'r> {
    /// Creates a stack that starts in `room`.
    #[inline]
    pub(super) fn new(room: &'r mut Room) -> Stack<'r> {
        let base: *mut u8 = room.0.as_mut_ptr().cast();
        Stack {
            base,
            end: base.wrapping_add(size_of::<Room>()),
            is_allocated: false,
            room: PhantomData,
        }
    }

    /// Returns the start of the space.
    #[inline]
    pub(super) fn base(&self) -> *mut u8 {
        self.base
    }

    /// Returns the end of the space.
    #[inline]
    pub(super) fn end(&self) -> *mut u8 {
        self.end
    }

    /// Makes room for `needed` bytes behind the first `all` bytes, which are all that is in the stack.
    #[expect(unsafe_code, reason = "the stack has parts of several types")]
    #[cold]
    #[inline(never)]
    pub(super) fn grow(&mut self, all: usize, needed: usize) -> Result<(), NoMemory> {
        let least = all
            .checked_add(needed)
            .and_then(|least| least.checked_next_multiple_of(ALIGN))
            .ok_or(NoMemory)?;
        let more = least.saturating_mul(4).min(isize::MAX.cast_unsigned() / ALIGN * ALIGN).max(least);
        // If there's no memory for that, there may be some for what is needed now.
        let (base, size) = allocate(more).or_else(|NoMemory| allocate(least))?;
        // SAFETY: that's what is in the stack, and the new one is larger.
        unsafe { copy(self.base, base, all) };
        self.free();
        self.is_allocated = true;
        self.base = base;
        self.end = base.wrapping_add(size);
        Ok(())
    }

    /// Frees the stack if it's an allocation.
    #[expect(unsafe_code, reason = "the stack has parts of several types")]
    fn free(&mut self) {
        if !self.is_allocated {
            return;
        }
        // SAFETY: `allocate` had a layout of this size and alignment.
        let layout = unsafe { Layout::from_size_align_unchecked(distance(self.base, self.end), ALIGN) };
        // SAFETY: `allocate` made it with this layout. The callers forget it.
        unsafe { dealloc(self.base, layout) };
    }
}

impl Drop for Stack<'_> {
    fn drop(&mut self) {
        self.free();
    }
}

/// Allocates `size` bytes, which isn't zero, and returns them with their number.
#[expect(unsafe_code, reason = "the stack has parts of several types")]
fn allocate(size: usize) -> Result<(*mut u8, usize), NoMemory> {
    let layout = Layout::from_size_align(size, ALIGN).map_err(|_| NoMemory)?;
    // SAFETY: `Stack::grow` asks for more bytes than there are, so the size isn't zero.
    let base = NonNull::new(unsafe { alloc(layout) }).ok_or(NoMemory)?;
    Ok((base.as_ptr(), size))
}

/// Returns the number of bytes from one place to a later one in the same allocation.
#[inline]
pub(super) fn distance(from: *mut u8, to: *mut u8) -> usize {
    to.addr() - from.addr()
}

/// Copies `length` bytes to another place.
///
/// # Safety
///
/// They have been written, there's room for them at `to`, and the two don't overlap.
#[expect(unsafe_code, reason = "parts move without a drop")]
#[inline]
pub(super) unsafe fn copy(from: *const u8, to: *mut u8, length: usize) {
    // SAFETY: as the caller promises.
    unsafe { ptr::copy_nonoverlapping(from, to, length) };
}
