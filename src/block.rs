//! One piece of memory for a whole tree of values.
//!
//! What a parse or a copy builds lies in a [`Block`], which is freed as a whole when its last owner goes. An owner is a
//! value outside of the block, or one in a list of the block that somebody has changed. Nothing else in it is ever
//! dropped by itself, so a tree of any size goes in one step.
//!
//! An [`Arena`] fills a block while it has a single owner. It consists of pieces, because nobody knows beforehand how
//! large the tree of a text gets, and what is in it is referred to by address, so nothing can move. Only a list that is
//! still being filled and has a piece to itself can, because nothing refers to it yet.
//!
//! A block that somebody changes in one place and copies in another is told apart by one bit, see [`Block::share`].

mod arena;

pub(crate) use crate::block::arena::{Arena, Beside};

use crate::index::IndexSlot;
use alloc::alloc::dealloc;
#[cfg(target_has_atomic = "ptr")]
use core::sync::atomic::fence;
use core::{
    alloc::Layout,
    ptr::NonNull,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// The alignment of everything in a block. The size of everything in it is a multiple of this.
pub(crate) const ALIGN: usize = 8;

/// From this number of owners on, the owners aren't counted any more and the block is never freed.
///
/// Only a program that leaks half as many values as there are addresses gets here. Without the limit the count would
/// start again at zero, and the block would be freed while there are owners.
const COUNTED: usize = isize::MAX.cast_unsigned();

/// The number that the owners are set to when they aren't counted any more. It's so far above [`COUNTED`] that no number
/// of threads takes it back below at the same moment.
const UNCOUNTED: usize = COUNTED + COUNTED / 2;

/// A block of up to this many bytes can be kept alive by a part of any size.
const KEPT: usize = 16 * 1024;

/// What a block starts with.
#[repr(C)]
struct Header {
    /// The start of the first piece, which this header is in.
    piece: Piece,
    /// The number of owners.
    owners: AtomicUsize,
    /// Whether two values may refer to the same list in the block.
    is_shared: AtomicBool,
    /// The piece that was added last.
    last: *mut Piece,
    /// The number of bytes in use.
    size: usize,
    /// The place for an index that was added last, or null.
    slots: *mut IndexSlot,
}

/// Whether a block can count its owners. That takes an instruction that changes a number in memory in one step, which some
/// small targets don't have. On those no value keeps a block, and all methods that change the count are out of reach.
///
/// `--cfg jstrict_unshared` builds the crate like that for any target.
pub(crate) const COUNTS_OWNERS: bool = cfg!(all(target_has_atomic = "ptr", not(jstrict_unshared)));

/// What every piece of a block starts with.
#[repr(C)]
struct Piece {
    /// The piece before it, or null.
    before: *mut Piece,
    /// The size of the piece with this.
    size: usize,
}

const _: () = assert!(
    align_of::<Header>() <= ALIGN && align_of::<IndexSlot>() <= ALIGN,
    "a block is not aligned for what is in it"
);

/// A reference to a block, which counts nothing by itself.
///
/// Whoever has one is an owner of the block, or in it, or in the middle of building it. So the block is alive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Block(NonNull<Header>);

impl Block {
    /// Returns the address of the block, whose lowest three bits are zero.
    #[inline]
    pub(crate) fn as_ptr(self) -> *mut () {
        self.0.as_ptr().cast()
    }

    /// Returns the block at an address, or `None` if that's null.
    ///
    /// # Safety
    ///
    /// The address comes from [`Block::as_ptr`] of a block that is alive for as long as the result is used.
    #[expect(unsafe_code, reason = "a text and a list store the address of their block")]
    #[inline]
    pub(crate) unsafe fn from_ptr(address: *mut ()) -> Option<Block> {
        NonNull::new(address.cast()).map(Block)
    }

    /// Returns the header.
    #[expect(unsafe_code, reason = "a block is referred to by address")]
    #[inline]
    fn header(&self) -> &Header {
        // SAFETY: a block is alive while there's a `Block`, and starts with its header. Nobody writes to the header after
        // `Arena::finish`, except to its atomics.
        unsafe { self.0.as_ref() }
    }

    /// Whether two values may refer to the same list in the block. As long as that isn't so, each list in it can be
    /// changed where it is by whoever has a `&mut` to it.
    #[inline]
    pub(crate) fn is_shared(self) -> bool {
        self.header().is_shared.load(Ordering::Relaxed)
    }

    /// Adds an owner that refers to the same list as another one.
    ///
    /// The order of this store to other memory doesn't matter. The two values that share a list come from one value, and
    /// a `&mut` to that list can't exist before the borrow for the copy has ended. Whatever ended it for another thread
    /// also makes this store visible there.
    #[inline]
    pub(crate) fn share(self) {
        self.header().is_shared.store(true, Ordering::Relaxed);
        self.add_owners(1);
    }

    /// Adds `count` owners.
    #[cfg(target_has_atomic = "ptr")]
    #[inline]
    pub(crate) fn add_owners(self, count: usize) {
        let owners = &self.header().owners;
        if count > 0 && owners.fetch_add(count, Ordering::Relaxed) >= COUNTED {
            owners.store(UNCOUNTED, Ordering::Relaxed);
        }
    }

    /// Adds `count` owners, and gives up counting. On this target no value is an owner of a block, so this is out of reach. If
    /// it weren't, the block would never be freed.
    #[cfg(not(target_has_atomic = "ptr"))]
    #[inline]
    pub(crate) fn add_owners(self, count: usize) {
        if count > 0 {
            self.header().owners.store(UNCOUNTED, Ordering::Relaxed);
        }
    }

    /// Takes an owner away, and frees the block if it was the last one.
    ///
    /// # Safety
    ///
    /// The caller is an owner, and nothing refers to the block for it after this.
    #[cfg(target_has_atomic = "ptr")]
    #[expect(unsafe_code, reason = "the last owner frees the block")]
    #[inline]
    pub(crate) unsafe fn remove_owner(self) {
        let owners = &self.header().owners;
        // If this is the only owner, nobody else can add one, and a load takes less time than a change.
        if owners.load(Ordering::Acquire) != 1 {
            let before = owners.fetch_sub(1, Ordering::Release);
            if before != 1 {
                if before >= COUNTED {
                    owners.store(UNCOUNTED, Ordering::Relaxed);
                }
                return;
            }
            // What the other owners did with the block has to happen before it's freed, as in an `Arc`.
            fence(Ordering::Acquire);
        }
        // SAFETY: the caller was the last owner.
        unsafe { free(self.0) };
    }

    /// Takes an owner away, and frees the block if there was never another one.
    ///
    /// # Safety
    ///
    /// The caller is an owner, and nothing refers to the block for it after this.
    #[cfg(not(target_has_atomic = "ptr"))]
    #[expect(unsafe_code, reason = "the only owner frees the block")]
    #[inline]
    pub(crate) unsafe fn remove_owner(self) {
        if self.header().owners.load(Ordering::Acquire) == 1 {
            // SAFETY: the caller was the only owner.
            unsafe { free(self.0) };
        }
    }

    /// Whether a part of `size` bytes is too small to keep the block alive on its own. If it's copied instead, no part
    /// keeps more memory than a constant and a multiple of its own size.
    #[inline]
    pub(crate) fn is_large_for(self, size: usize) -> bool {
        let whole = self.header().size;
        whole > KEPT && size < whole / 4
    }
}

/// Frees a block with everything in it.
///
/// # Safety
///
/// Nobody uses the block any more, and `last` and `slots` of its header are up to date.
#[expect(unsafe_code, reason = "a block is allocated piece by piece")]
#[inline(never)]
unsafe fn free(header: NonNull<Header>) {
    // SAFETY: the block is still there.
    let Header { last, mut slots, .. } = unsafe { header.read() };
    while !slots.is_null() {
        // SAFETY: `Arena::add_slot` put it there, and nobody uses it any more. It's in the list once.
        let slot = unsafe { slots.read() };
        slots = slot.next();
    }
    let mut piece = last;
    while !piece.is_null() {
        // SAFETY: the pieces form a list that ends with null.
        let Piece { before, size } = unsafe { piece.read() };
        // SAFETY: `Arena::add_piece` or `Arena::resize` allocated the piece with this size and alignment, so they make a layout.
        let layout = unsafe { Layout::from_size_align_unchecked(size, ALIGN) };
        // SAFETY: as above, and nothing in the piece is used after this.
        unsafe { dealloc(piece.cast(), layout) };
        piece = before;
    }
}
