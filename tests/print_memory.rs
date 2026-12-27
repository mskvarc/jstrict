//! What printing a long string leaves behind on the thread that printed it.
use jstrict::{Print, Value};
use std::{
	alloc::{GlobalAlloc, Layout, System},
	sync::atomic::{AtomicUsize, Ordering},
};

/// Counts the bytes allocated and not yet freed.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
	unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
		LIVE.fetch_add(layout.size(), Ordering::Relaxed);
		unsafe { System.alloc(layout) }
	}

	unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
		LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
		unsafe { System.dealloc(block, layout) }
	}
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The thread keeps its escape buffer, so a buffer that grew with the longest string
/// ever printed would hold on to six times its length for as long as the thread lives.
#[test]
fn printing_a_long_string_leaves_no_memory_behind() {
	let value = Value::String("a\u{1}\"é".repeat(2_000_000).into());
	let before = LIVE.load(Ordering::Relaxed);
	let printed = value.compact_print().to_string();
	assert!(printed.len() > 10_000_000);
	drop(printed);
	let kept = LIVE.load(Ordering::Relaxed).saturating_sub(before);
	assert!(kept < 200_000, "{kept} bytes are kept");
}
