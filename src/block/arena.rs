//! Fills a block, piece by piece.

use crate::{
    block::{ALIGN, Block, Header, Piece, free},
    index::IndexSlot,
    memory::NoMemory,
};
use alloc::alloc::{alloc, realloc};
use core::{
    alloc::Layout,
    mem::ManuallyDrop,
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, AtomicUsize},
};

/// The most bytes of the first piece. By the time it's full, the rest can be guessed.
const FIRST: usize = 16 * 1024;

/// The most bytes that a value needs for each byte of its text. An array has 32 for itself and 8 in front of its items, and its
/// shortest text is `[]`. The shortest one of a number with its comma has two bytes too, and needs 32.
const DENSEST: usize = 20;

/// What the first piece has room for if the text isn't too short for that: a small object with two members.
const LEAST: usize = 136;

/// How many bytes a list has if it's worth a look whether there's a lot of space left behind it.
const LONG: usize = 1024;

/// The bytes of a place for an index.
const SLOT: usize = size_of::<IndexSlot>().next_multiple_of(ALIGN);

/// Allocates a piece of `size` bytes, and returns it with its size.
#[expect(unsafe_code, reason = "a block is allocated piece by piece")]
fn allocate(size: usize) -> Result<(NonNull<Piece>, usize), NoMemory> {
    let layout = Layout::from_size_align(size, ALIGN).map_err(|_| NoMemory)?;
    // SAFETY: the size isn't zero, because every piece has a header.
    let piece = unsafe { alloc(layout) };
    Ok((NonNull::new(piece).ok_or(NoMemory)?.cast(), size))
}

/// Returns the largest of four sizes for each power of two that isn't above `most`, or `most` if that would be below `least`.
///
/// Many allocators have blocks of these sizes and round up to them, so a guess of another size would leave room behind it that
/// nobody can use.
fn step(most: usize, least: usize) -> usize {
    let bits = (usize::BITS - most.leading_zeros()).saturating_sub(3).max(ALIGN.trailing_zeros());
    let step = most >> bits << bits;
    if step < least { most / ALIGN * ALIGN } else { step }
}

/// Returns how many bytes `left` bytes of a text need if the first `read` ones needed `used`, or `None` if that can't be
/// calculated.
///
/// The product of two sizes is often too large for a `usize` of 32 bits.
fn in_proportion(left: usize, used: usize, read: usize) -> Option<usize> {
    let [left, used, read] = [left, used, read.max(1)].map(u64::try_from);
    usize::try_from(left.ok()?.checked_mul(used.ok()?)? / read.ok()?).ok()
}

/// What a new piece has to do with beside the text that is still to come.
#[derive(Clone, Copy)]
pub(crate) struct Beside {
    /// The bytes that the caller has filled in the free space and copies to the new piece. They don't count as used.
    pub(crate) moving: usize,
    /// The bytes that have been read and will come to the block later.
    pub(crate) waiting: usize,
}

/// A block that is being filled.
///
/// Lists go to the start of the free space and texts to its end. A list can be in the free space for as long as it
/// grows, because it takes all of it until it's done.
pub(crate) struct Arena {
    /// The block, once there's a piece.
    block: Option<Block>,
    /// The piece that is being filled, or null.
    piece: *mut Piece,
    /// The start of the free space.
    start: *mut u8,
    /// The end of the free space.
    end: *mut u8,
    /// The number of bytes in use if there were no free space.
    full: usize,
    /// The least number of bytes that the first piece has room for.
    first: usize,
    /// The length of the text that the block is filled from, or zero if there's none.
    length: usize,
    /// The place for an index that was added last, or null.
    slots: *mut IndexSlot,
}

impl Arena {
    /// Starts a block for a text of `length` bytes, whose first piece should have about `first` bytes. It allocates nothing
    /// yet.
    #[inline]
    pub(crate) fn for_text(length: usize, first: usize) -> Arena {
        Arena::new(first.clamp(LEAST, FIRST), length)
    }

    /// Starts a block for a copy of values, which take about `size` bytes. It allocates nothing yet.
    #[inline]
    pub(crate) fn for_copy(size: usize) -> Arena {
        Arena::new(size, 0)
    }

    /// Starts a block whose first piece has room for `first` bytes, for a text of `length` bytes.
    #[inline]
    fn new(first: usize, length: usize) -> Arena {
        Arena {
            block: None,
            piece: ptr::null_mut(),
            start: ptr::null_mut(),
            end: ptr::null_mut(),
            full: 0,
            first,
            length,
            slots: ptr::null_mut(),
        }
    }

    /// Returns the block, if there's something in it.
    #[inline]
    pub(crate) fn block(&self) -> Option<Block> {
        self.block
    }

    /// Returns the start of the free space.
    #[inline]
    pub(crate) fn start(&self) -> *mut u8 {
        self.start
    }

    /// Returns the end of the free space.
    #[inline]
    pub(crate) fn end(&self) -> *mut u8 {
        self.end
    }

    /// Returns the number of bytes in the free space.
    #[inline]
    pub(crate) fn room(&self) -> usize {
        self.end.addr() - self.start.addr()
    }

    /// Returns the number of bytes in use.
    #[inline]
    pub(crate) fn used(&self) -> usize {
        self.full - self.room()
    }

    /// Takes `size` bytes from the start of the free space, or fewer if there aren't that many.
    #[inline]
    pub(crate) fn take_start(&mut self, size: usize) {
        self.start = self.start.wrapping_add(size.next_multiple_of(ALIGN).min(self.room()));
    }

    /// Takes `size` bytes from the end of the free space, or fewer if there aren't that many. Returns their place.
    #[inline]
    pub(crate) fn take_end(&mut self, size: usize) -> *mut u8 {
        self.end = self.end.wrapping_sub(size.next_multiple_of(ALIGN).min(self.room()));
        self.end
    }

    /// Adds a piece with a free space of at least `needed` bytes, after `read` bytes of the text. The free space that
    /// there was stays empty.
    #[expect(unsafe_code, reason = "a block is allocated piece by piece")]
    #[cold]
    #[inline(never)]
    pub(crate) fn add_piece(&mut self, needed: usize, beside: Beside, read: usize) -> Result<(), NoMemory> {
        let used = self.used();
        let header = if self.block.is_none() { size_of::<Header>() } else { size_of::<Piece>() };
        let front = header.next_multiple_of(ALIGN);
        let least = needed
            .checked_add(front)
            .and_then(|least| least.checked_next_multiple_of(ALIGN))
            .ok_or(NoMemory)?;
        let size = self.size(self.guess(needed, beside, read), beside.moving + front).max(least);
        // If there's no memory for the guess, there may be some for what is needed now.
        let (new, size) = allocate(size).or_else(|NoMemory| allocate(least))?;
        let (start, piece) = (new.as_ptr().cast::<u8>(), new.as_ptr());
        let header = Piece { before: self.piece, size };
        if self.block.is_none() {
            let header = Header {
                piece: header,
                owners: AtomicUsize::new(1),
                is_shared: AtomicBool::new(false),
                last: piece,
                size: 0,
                slots: ptr::null_mut(),
            };
            // SAFETY: the piece has room for the header, and is aligned for it.
            unsafe { new.cast().write(header) };
            self.block = Some(Block(new.cast()));
        } else {
            // SAFETY: the piece has room for its header, and is aligned for it.
            unsafe { new.write(header) };
        }
        self.piece = piece;
        self.start = start.wrapping_add(front);
        self.end = start.wrapping_add(size);
        self.full = used + self.room();
        Ok(())
    }

    /// Returns how many more bytes a list of `length` bytes without others in it needs room for at the least when it moves, after
    /// `read` bytes of the text.
    ///
    /// It usually gets far more, see [`Arena::guess`]. But also with little memory left, it may not move for every few parts,
    /// because then the time wouldn't be linear.
    pub(crate) fn growth(&self, length: usize, read: usize) -> usize {
        let rest = if self.length == 0 {
            usize::MAX
        } else {
            self.length.saturating_sub(read).saturating_mul(DENSEST)
        };
        rest.min(length / 8)
    }

    /// Whether all of the current piece behind its header is free space. Then nothing refers to an address in the piece. If it's
    /// the first one, nothing refers to the block either.
    #[expect(unsafe_code, reason = "a piece is referred to by address")]
    fn is_alone(&self) -> bool {
        if self.piece.is_null() {
            return false;
        }
        // SAFETY: `add_piece` or `resize` has written the header of the piece.
        let Piece { size, .. } = unsafe { self.piece.read() };
        let start = self.piece.cast::<u8>();
        self.start == start.wrapping_add(self.front()) && self.end == start.wrapping_add(size)
    }

    /// Returns the size of what the current piece starts with.
    #[inline]
    fn front(&self) -> usize {
        let is_first = self.block.is_some_and(|block| block.as_ptr() == self.piece.cast());
        let header = if is_first { size_of::<Header>() } else { size_of::<Piece>() };
        header.next_multiple_of(ALIGN)
    }

    /// Makes the free space of the current piece larger, after `read` bytes of the text, so that it has at least `needed` bytes.
    /// The caller has filled its first `moving` bytes, and they move along, so a list that grows this way leaves no hole behind.
    /// Returns `false` if there's something else in the piece, and then nothing has changed.
    pub(crate) fn enlarge(&mut self, needed: usize, moving: usize, read: usize) -> Result<bool, NoMemory> {
        if !self.is_alone() {
            return Ok(false);
        }
        let front = self.front();
        let least = needed
            .checked_add(front)
            .and_then(|least| least.checked_next_multiple_of(ALIGN))
            .ok_or(NoMemory)?;
        let size = self.size(self.guess(needed, Beside { moving, waiting: 0 }, read), moving + front).max(least);
        self.resize(size).or_else(|NoMemory| self.resize(least)).map(|()| true)
    }

    /// Gives back what is free behind a list, which ends after `read` bytes of the text and has the first `length` bytes of the
    /// free space. Returns whether the list has moved.
    #[inline]
    pub(crate) fn fit(&mut self, length: usize, read: usize) -> bool {
        length >= LONG && self.trim(length + SLOT, read)
    }

    /// Gives back what is free in the current piece behind its first `length` bytes, after `read` bytes of the text. It does so
    /// only if that's a lot, if the rest of the text won't need it and if there's nothing else in the piece. Without a text
    /// nobody knows what is still to come. Returns whether it did.
    #[inline(never)]
    fn trim(&mut self, length: usize, read: usize) -> bool {
        let spare = self.room().saturating_sub(length);
        let rest = self.length.saturating_sub(read).saturating_mul(DENSEST);
        let is_much = spare / 2 > rest && spare > length / 8 && spare >= LEAST;
        // Without memory for a smaller piece, the list stays in the larger one.
        self.length > 0 && is_much && self.is_alone() && self.resize((self.front() + length + rest).next_multiple_of(ALIGN)).is_ok()
    }

    /// Changes the size of the current piece, in which there's nothing except what is in its free space. That stays, as far as
    /// the new size goes.
    #[expect(unsafe_code, reason = "a block is allocated piece by piece")]
    #[cold]
    #[inline(never)]
    fn resize(&mut self, size: usize) -> Result<(), NoMemory> {
        debug_assert!(self.is_alone(), "something else refers to the piece");
        let (used, front) = (self.used(), self.front());
        let is_first = self.block.is_some_and(|block| block.as_ptr() == self.piece.cast());
        Layout::from_size_align(size, ALIGN).map_err(|_| NoMemory)?;
        // SAFETY: `add_piece` or this function has written the header of the piece.
        let Piece { before, size: old } = unsafe { self.piece.read() };
        // SAFETY: the piece was allocated with this size and alignment, so they make a layout.
        let layout = unsafe { Layout::from_size_align_unchecked(old, ALIGN) };
        // SAFETY: the piece comes from the same allocator with this layout. The new size isn't zero, because it has room for the
        // header, and it makes a layout, as tried above.
        let new = unsafe { realloc(self.piece.cast(), layout, size) };
        let new: NonNull<Piece> = NonNull::new(new).ok_or(NoMemory)?.cast();
        // SAFETY: the piece has room for its header, which is what every header starts with.
        unsafe { new.write(Piece { before, size }) };
        if is_first {
            self.block = Some(Block(new.cast()));
        }
        self.piece = new.as_ptr();
        let start = self.piece.cast::<u8>();
        self.start = start.wrapping_add(front);
        self.end = start.wrapping_add(size);
        self.full = used + self.room();
        Ok(())
    }

    /// Returns the size of a piece with `rest` bytes for the rest of the text beside `taken` others.
    ///
    /// The first guess for a text is a high one, so a seventh of that may go. Any other gets up to an eighth of the rest on top.
    fn size(&self, rest: usize, taken: usize) -> usize {
        let whole = rest.saturating_add(taken);
        if self.block.is_none() && self.length > 0 {
            step(whole, whole - whole / 7)
        } else {
            step(whole.saturating_add(rest / 8), whole)
        }
    }

    /// Guesses how many more bytes than those that move a new piece should have, if `needed` bytes are needed now, after `read`
    /// bytes of the text.
    fn guess(&self, needed: usize, Beside { moving, waiting }: Beside, read: usize) -> usize {
        let used = self.used() + moving;
        let left = self.length.saturating_sub(read);
        if self.length == 0 {
            return if self.block.is_none() { self.first } else { used.max(moving) };
        }
        if left == 0 {
            // Behind the end of the text there's nothing more to come.
            return 0;
        }
        if self.block.is_none() {
            return self.first.min(left.saturating_mul(DENSEST)).max(needed);
        }
        // The text itself tells how many bytes the rest of it needs. The limits are there for a text that isn't the same
        // everywhere. With the lower one there are few pieces, and with the upper one the start of a text can't ask for much
        // more memory than the text needs.
        let most = left.saturating_mul(used / read.max(1) + 1);
        let rest = in_proportion(left, used, read).unwrap_or(most);
        let all = left.saturating_mul(DENSEST).saturating_add(waiting);
        // A list that moves gets room for at least as many parts again.
        rest.clamp(used / 8, used.saturating_mul(8)).max(moving).min(all)
    }

    /// Adds an empty place for an index, after `read` bytes of the text and with `waiting` bytes that will come later.
    #[expect(unsafe_code, reason = "a place for an index lies in the block")]
    #[inline(never)]
    pub(crate) fn add_slot(&mut self, waiting: usize, read: usize) -> Result<*mut IndexSlot, NoMemory> {
        if self.room() < SLOT {
            self.add_piece(SLOT, Beside { moving: 0, waiting }, read)?;
        }
        let slot: *mut IndexSlot = self.take_end(size_of::<IndexSlot>()).cast();
        // SAFETY: the place has just been taken from the free space, which had room for it, and is aligned.
        unsafe { slot.write(IndexSlot::new(self.slots)) };
        self.slots = slot;
        Ok(slot)
    }

    /// Hands the block over with one owner, which is the caller, or returns `None` if there's nothing in it.
    pub(crate) fn finish(self) -> Option<Block> {
        let this = ManuallyDrop::new(self);
        this.close();
        this.block
    }

    /// Writes to the header what the block needs once it's done.
    #[expect(unsafe_code, reason = "a block is referred to by address")]
    fn close(&self) {
        if let Some(Block(mut header)) = self.block {
            // SAFETY: nobody else has a reference to the block before `finish` returns it.
            let header = unsafe { header.as_mut() };
            header.last = self.piece;
            header.size = self.used();
            header.slots = self.slots;
        }
    }
}

/// Frees a block that nobody got.
impl Drop for Arena {
    #[expect(unsafe_code, reason = "a block is allocated piece by piece")]
    fn drop(&mut self) {
        self.close();
        if let Some(Block(header)) = self.block {
            // SAFETY: the block hasn't been handed over, so nobody else refers to it, and `close` has written the header.
            unsafe { free(header) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ALIGN, in_proportion, step};

    #[test]
    fn the_rest_of_a_large_text_needs_as_much_as_its_start() {
        for (left, used, read, expected) in [
            (0, 5, 5, 0),
            (300, 7, 2, 1_050),
            (7, 3, 0, 21),
            (3_000_000_000, 4_000_000, 3_000_000, 4_000_000_000),
        ] {
            assert_eq!(in_proportion(left, used, read), Some(expected), "{left} after {read}");
        }
        assert_eq!(in_proportion(usize::MAX, usize::MAX, 1), None);
    }

    #[test]
    fn a_step_is_a_size_of_allocators_and_never_above_the_size() {
        for (most, expected) in [(8, 8), (40, 40), (100, 96), (184, 160), (192, 192), (5_000, 4_096), (7_200, 7_168)] {
            assert_eq!(step(most, 0), expected, "{most}");
        }
        for most in [0, 1, 7, 8, 100, 184, usize::MAX / 2, usize::MAX - 1, usize::MAX] {
            for least in [0, most / 2, most - most / 7, most] {
                let step = step(most, least);
                assert!(step <= most && step.is_multiple_of(ALIGN), "{step} for {most}");
                assert!(least - least.min(step) < ALIGN, "{step} for at least {least}");
            }
        }
    }
}
