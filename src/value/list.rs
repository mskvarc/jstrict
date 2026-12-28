//! The parts of an array or an object.
//!
//! A [`List`] has one of three forms.
//!
//! - *Frozen*: the parts lie in a [`Block`], as a parse or a copy has left them. The list is one owner of the block, or
//!   lies in it itself and isn't one. The parts own nothing, because nobody drops them.
//! - *Thawed*: the parts lie in a block too, but they can be changed. The list is an owner of the block, and so are the
//!   long texts and the containers among the parts.
//! - *Heap*: the parts lie in a `Vec` that has been taken apart.
//!
//! The first `&mut` to the parts thaws a frozen list. If no other value can refer to it, that happens where it is, and
//! otherwise the parts move into a `Vec`. Whatever makes a list longer moves them too.
//!
//! A list inside a frozen list is always frozen, since a `&mut` to it needs one to the list around it.

mod copies;
mod lent;
mod parts;
#[cfg(test)]
#[cfg(feature = "std")]
mod tests;

pub(super) use crate::value::list::{lent::Lent, parts::Parts};

use crate::{
    block::Block,
    memory::{self, NoMemory},
};
use alloc::vec::Vec;
use core::{
    marker::PhantomData,
    mem::{self, ManuallyDrop},
    ptr::{self, NonNull},
    slice,
};

/// Marks the pointer to the block of a thawed list.
const THAWED: usize = 0b01;

/// Marks the capacity of a `Vec`, which is shifted by [`SHIFT`].
const HEAP: usize = 0b10;

/// How far a capacity is shifted. A part has more than four bytes, so no bit is lost.
const SHIFT: u32 = 2;

/// The number of bytes in front of the parts in a block. The number of bytes of everything in the list is stored there.
pub(super) const FRONT: usize = 8;

/// Something that a list holds.
pub(super) trait Part: Clone {
    /// Returns how many owners of its block this is once the list it's in has thawed.
    fn owners(&self) -> usize;

    /// Whether it has no other part inside.
    fn is_flat(&self) -> bool;

    /// Whether everything about it is in its own bytes, so that nothing happens when it's dropped.
    fn is_bare(&self) -> bool;

    /// Drops what is deep inside the parts, so that dropping the parts themselves doesn't recurse.
    fn release(parts: &mut [Self]);
}

/// How a list stores the number of its parts.
pub(super) trait Length: Copy {
    /// The number of an empty list.
    const ZERO: Self;

    /// Returns the number.
    fn get(self) -> usize;

    /// Stores the number. Panics if there are more parts than such a list can have.
    fn of(count: usize) -> Self;
}

impl Length for usize {
    const ZERO: usize = 0;

    #[inline]
    fn get(self) -> usize {
        self
    }

    #[inline]
    fn of(count: usize) -> usize {
        count
    }
}

/// Where the parts of a list are, and who owns what is in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// They lie in the block and own nothing.
    Frozen(Block),
    /// They lie in the block and own what is in them.
    Thawed(Block),
    /// They lie in a `Vec` with this capacity.
    Heap(usize),
}

/// The parts of an array or an object. The module describes the forms.
#[repr(C)]
pub(super) struct List<T: Part, L: Length = usize> {
    /// The number of parts. It comes first, because that of an object has the byte in it that tells the kinds of a value
    /// apart.
    length: L,
    /// The first part.
    items: NonNull<T>,
    /// The address of the block, or the capacity of the `Vec`. The two lowest bits say which form the list has.
    owner: *mut (),
    /// The list has parts.
    parts: PhantomData<T>,
}

#[expect(unsafe_code, reason = "the list has pointers")]
// SAFETY: a list owns its parts, or shares them without a change, as an `Arc` does. That needs both traits of the parts.
// The owners of a block are counted atomically.
unsafe impl<T: Part + Send + Sync, L: Length + Send> Send for List<T, L> {}

#[expect(unsafe_code, reason = "the list has pointers")]
// SAFETY: as for `Send`.
unsafe impl<T: Part + Send + Sync, L: Length + Sync> Sync for List<T, L> {}

impl<T: Part, L: Length> List<T, L> {
    /// Creates an empty list.
    pub(super) const fn new() -> List<T, L> {
        List {
            length: L::ZERO,
            items: NonNull::dangling(),
            owner: ptr::without_provenance_mut(HEAP),
            parts: PhantomData,
        }
    }

    /// Takes over the parts of a `Vec`.
    pub(super) fn from_vec(list: Vec<T>) -> List<T, L> {
        // This can panic, and then the `Vec` is dropped.
        let length = L::of(list.len());
        let mut list = ManuallyDrop::new(list);
        List {
            length,
            items: NonNull::new(list.as_mut_ptr()).unwrap_or(NonNull::dangling()),
            owner: ptr::without_provenance_mut(list.capacity() << SHIFT | HEAP),
            parts: PhantomData,
        }
    }

    /// Returns a frozen list.
    ///
    /// # Safety
    ///
    /// `items` has `count` parts in `block`, behind [`FRONT`] bytes with the number of bytes of everything in them. The
    /// parts own nothing. The list becomes an owner of the block, or lies in the block and is never dropped.
    #[expect(unsafe_code, reason = "a block is filled before there's a list of it")]
    #[inline]
    pub(super) unsafe fn frozen(items: NonNull<T>, count: usize, block: Block) -> List<T, L> {
        List {
            length: L::of(count),
            items,
            owner: block.as_ptr(),
            parts: PhantomData,
        }
    }

    /// Returns the form of the list.
    #[expect(unsafe_code, reason = "the list stores the address of its block")]
    #[inline]
    fn form(&self) -> Form {
        let bits = self.owner.addr();
        if bits & HEAP != 0 {
            return Form::Heap(bits >> SHIFT);
        }
        // SAFETY: without `HEAP`, this is the address of a block and maybe `THAWED`. The list is an owner of the block, or
        // lies in it.
        match unsafe { Block::from_ptr(self.owner.map_addr(|bits| bits & !THAWED)) } {
            Some(block) if bits & THAWED == 0 => Form::Frozen(block),
            Some(block) => Form::Thawed(block),
            None => Form::Heap(0),
        }
    }

    /// Whether the parts own nothing.
    #[inline]
    pub(super) fn is_frozen(&self) -> bool {
        self.owner.addr() & (HEAP | THAWED) == 0
    }

    /// Whether the parts lie in a `Vec`.
    #[inline]
    pub(super) fn is_heap(&self) -> bool {
        self.owner.addr() & HEAP != 0
    }

    /// Whether the list has no parts and no memory for any.
    #[inline]
    pub(super) fn is_new(&self) -> bool {
        self.owner.addr() == HEAP
    }

    /// Returns the number of parts.
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.length.get()
    }

    /// Returns the parts.
    #[expect(unsafe_code, reason = "the parts are behind a pointer")]
    #[inline]
    pub(super) fn as_slice(&self) -> &[T] {
        // SAFETY: `items` has `length` parts. They stay where they are for as long as the list is borrowed, because it's an
        // owner of its block, or the list around it is, or it has the `Vec` for itself.
        unsafe { slice::from_raw_parts(self.items.as_ptr(), self.len()) }
    }

    /// Whether both lists have the same parts in the same place, as a list and its copy have until one of them is changed.
    /// This holds for two new lists without parts too.
    #[inline]
    pub(super) fn is_same_place(&self, other: &List<T, L>) -> bool {
        self.items == other.items && self.len() == other.len()
    }

    /// Returns the parts for changes, and thaws the list for that.
    #[expect(unsafe_code, reason = "the parts are behind a pointer")]
    #[inline]
    pub(super) fn as_mut_slice(&mut self) -> &mut [T] {
        if self.is_frozen() {
            self.thaw();
        }
        // SAFETY: as in `as_slice`. The list isn't frozen any more, so nobody else refers to the parts.
        unsafe { slice::from_raw_parts_mut(self.items.as_ptr(), self.len()) }
    }

    /// Makes the parts of a frozen list the owners of what is in them. If another value may refer to the same parts, they
    /// are copied into a `Vec` for that.
    #[inline(never)]
    fn thaw(&mut self) {
        let Form::Frozen(block) = self.form() else { return };
        block.add_owners(self.as_slice().iter().map(Part::owners).sum());
        if block.is_shared() {
            let list = self.moved_to(Vec::new(), 0);
            // The list was an owner of the block, and gives that up here.
            *self = List::from_vec(list);
        } else {
            self.owner = self.owner.map_addr(|bits| bits | THAWED);
        }
    }

    /// Moves the parts into `list`, which is empty, makes space for `spare` more, and returns it. This list must not drop them
    /// after this, unless they own nothing.
    #[expect(unsafe_code, reason = "parts leave a block without a drop")]
    fn moved_to(&self, mut list: Vec<T>, spare: usize) -> Vec<T> {
        list.reserve_exact(self.len() + spare);
        // SAFETY: both have room for that many parts, and a `Vec` doesn't overlap with anything.
        unsafe { ptr::copy_nonoverlapping(self.items.as_ptr(), list.as_mut_ptr(), self.len()) };
        // SAFETY: that many parts have been written.
        unsafe { list.set_len(self.len()) };
        list
    }

    /// Moves the parts of a frozen list into a `Vec`, and leaves what is in them where it is. This list wasn't an owner of
    /// the block, and neither are the parts after this.
    ///
    /// # Safety
    ///
    /// Before this list is dropped, copied or lent, its parts do the same or get replaced without a drop.
    #[expect(unsafe_code, reason = "the parts don't become owners by this")]
    pub(super) unsafe fn leave_block(&mut self) -> Result<(), NoMemory> {
        if self.is_frozen() {
            let list = self.moved_to(memory::list(self.len())?, 0);
            mem::forget(mem::replace(self, List::from_vec(list)));
        }
        Ok(())
    }

    /// Returns the parts as a `Vec`.
    pub(super) fn into_vec(self) -> Vec<T> {
        self.into_vec_with(0)
    }

    /// Returns the parts as a `Vec`. If they have to move for that, it has space for `spare` more.
    #[expect(unsafe_code, reason = "a `Vec` is put together again")]
    fn into_vec_with(mut self, spare: usize) -> Vec<T> {
        if self.is_frozen() {
            self.thaw();
        }
        if let Form::Heap(capacity) = self.form() {
            let list = ManuallyDrop::new(self);
            // SAFETY: `from_vec` took this apart.
            return unsafe { Vec::from_raw_parts(list.items.as_ptr(), list.len(), capacity) };
        }
        let list = self.moved_to(Vec::new(), spare);
        self.length = L::ZERO;
        list
    }

    /// Lends the parts as a `Vec`.
    #[inline]
    pub(super) fn lend(&mut self) -> Lent<'_, T, L> {
        Lent::new(self, 0)
    }

    /// Lends the parts as a `Vec` that is about to grow. If they have to move for that, there's space for as many again.
    #[inline]
    pub(super) fn lend_to_grow(&mut self) -> Lent<'_, T, L> {
        let spare = self.len().max(4);
        Lent::new(self, spare)
    }

    /// Removes the part at `at`, and moves the later ones forward.
    ///
    /// # Panics
    ///
    /// Panics if there's no part at `at`.
    pub(super) fn remove(&mut self, at: usize) -> Option<T> {
        let parts = self.as_mut_slice();
        assert!(at < parts.len(), "there is no part at {at}, because there are {count}", count = parts.len());
        parts.get_mut(at..)?.rotate_left(1);
        self.pop()
    }

    /// Removes the last part. This never allocates if the list isn't frozen.
    #[expect(unsafe_code, reason = "a part leaves the list without a drop")]
    pub(super) fn pop(&mut self) -> Option<T> {
        let last = NonNull::from(self.as_mut_slice().last_mut()?);
        self.length = L::of(self.len() - 1);
        // SAFETY: the list has just forgotten the part, so it's read once.
        Some(unsafe { last.read() })
    }
}

impl<T: Part, L: Length> Drop for List<T, L> {
    #[expect(unsafe_code, reason = "a list gives back what it owns")]
    #[inline]
    fn drop(&mut self) {
        match self.form() {
            Form::Heap(0) => {}
            // SAFETY: the list was an owner. One that lies in its block isn't dropped.
            Form::Frozen(block) => unsafe { block.remove_owner() },
            Form::Thawed(block) => {
                self.drop_parts();
                // SAFETY: the list was an owner. It goes after its parts, so the block isn't freed while one of them is being
                // dropped.
                unsafe { block.remove_owner() };
            }
            Form::Heap(_) => {
                T::release(self.as_mut_slice());
                drop(mem::replace(self, List::new()).into_vec());
            }
        }
    }
}

impl<T: Part, L: Length> List<T, L> {
    /// Drops the parts of a thawed list. Kept out of line, because few lists are changed.
    #[expect(unsafe_code, reason = "the parts don't lie in a `Vec`")]
    #[inline(never)]
    fn drop_parts(&mut self) {
        T::release(self.as_mut_slice());
        let parts = ptr::from_mut(self.as_mut_slice());
        self.length = L::ZERO;
        // SAFETY: the list owned the parts and has just forgotten them.
        unsafe { parts.drop_in_place() };
    }
}
