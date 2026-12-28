//! The allocator of these tests. It counts the bytes that each thread holds, and refuses a block that is larger than the
//! thread allows, or that makes them too many.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    ptr,
    thread,
};

/// Where the count of a thread starts. A thread can give back a block that another one asked for, as a new thread on Windows
/// does before its test runs, so the count has to have room below its start.
const NOTHING: usize = usize::MAX / 2;

thread_local! {
    /// The bytes that this thread has asked for and not given back, on top of [`NOTHING`].
    static HELD: Cell<usize> = const { Cell::new(NOTHING) };
    /// The size of the largest block that this thread may have.
    static LARGEST: Cell<usize> = const { Cell::new(usize::MAX) };
    /// The most bytes that it has held at once.
    static PEAK: Cell<usize> = const { Cell::new(NOTHING) };
    /// The most bytes that this thread may hold.
    static MOST: Cell<usize> = const { Cell::new(usize::MAX) };
    /// The size of the last block.
    static LAST: Cell<usize> = const { Cell::new(0) };
    /// How many more blocks this thread gets before one is refused, or `usize::MAX` if none is.
    static LEFT: Cell<usize> = const { Cell::new(usize::MAX) };
    /// Whether every block after the refused one is refused too.
    static FOR_GOOD: Cell<bool> = const { Cell::new(false) };
    /// Whether a block was refused because this thread had got as many as it may have.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
    /// The size of the blocks that are always there.
    static SPARED: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// The allocator of the system, with a count and a limit.
struct Counted;

#[global_allocator]
static ALLOCATOR: Counted = Counted;

#[expect(unsafe_code, reason = "an allocator is unsafe to write")]
// SAFETY: every block is one of the system for the same layout. The counters allocate nothing.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let held = HELD.get().wrapping_add(layout.size());
        if layout.size() > LARGEST.get() || (layout.size() != SPARED.get() && held > MOST.get()) {
            return ptr::null_mut();
        }
        match LEFT.get() {
            usize::MAX => {}
            _ if layout.size() == SPARED.get() => {}
            0 => {
                REFUSED.set(true);
                LEFT.set(if FOR_GOOD.get() { 0 } else { usize::MAX });
                return ptr::null_mut();
            }
            left => LEFT.set(left - 1),
        }
        HELD.set(held);
        PEAK.set(PEAK.get().max(held));
        LAST.set(layout.size());
        // SAFETY: the caller keeps the conditions of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        HELD.set(HELD.get().wrapping_sub(layout.size()));
        // SAFETY: the system gave this block for the same layout.
        unsafe { System.dealloc(block, layout) }
    }
}

/// The bytes that this thread holds, counted from an arbitrary start, so only the difference of two counts says something.
pub(crate) fn held() -> usize {
    HELD.get()
}

/// What `call` gives, and the most bytes that it holds at once beside those that were there before it.
pub(crate) fn most_held<T>(call: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.get();
    PEAK.set(before);
    let answer = call();
    (answer, PEAK.get() - before)
}

/// What `call` gives if it may hold `most` bytes at once beside those that were there before it.
pub(crate) fn holding_at_most<T>(most: usize, call: impl FnOnce() -> T) -> T {
    MOST.set(HELD.get() + most);
    let answer = call();
    MOST.set(usize::MAX);
    answer
}

/// What happens after a block that is refused.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Then {
    /// The next one is there again.
    Recovers,
    /// All the others are refused too.
    StaysOut,
}

/// What `call` gives if it gets `blocks` blocks and then none, and whether it asked for one more.
pub(crate) fn with_only<T>(blocks: usize, then: Then, call: impl FnOnce() -> T) -> (T, bool) {
    FOR_GOOD.set(matches!(then, Then::StaysOut));
    LEFT.set(blocks);
    let answer = call();
    LEFT.set(usize::MAX);
    (answer, REFUSED.replace(false))
}

/// What `call` gives if no block may have more than `largest` bytes.
pub(crate) fn with_blocks_of<T>(largest: usize, call: impl FnOnce() -> T) -> T {
    LARGEST.set(largest);
    let answer = call();
    LARGEST.set(usize::MAX);
    answer
}

/// From now on this thread always gets a block of the size of its last one, whatever [`holding_at_most`] says.
pub(crate) fn spare_blocks_like_the_last() {
    SPARED.set(LAST.get());
}

#[test]
fn a_thread_that_gives_back_a_block_of_another_one_counts_its_own() {
    let block = vec![0_u8; 1_000];
    let counted = thread::spawn(move || {
        drop(block);
        let before = held();
        let (own, most) = most_held(|| Vec::<u8>::with_capacity(5_000));
        let kept = held() - before;
        drop(own);
        (most, kept, holding_at_most(6_000, || Vec::<u8>::new().try_reserve_exact(5_000).is_ok()))
    });
    assert_eq!(counted.join().unwrap(), (5_000, 5_000, true));
}
