//! The parser on texts that end where the memory of the process ends, so that a read past the end is a crash and not a
//! byte that happens to be there.
//!
//! The allocator of this test puts every block in front of a page that cannot be read. The parser works on a copy of the
//! text, so its own buffer ends there, and so do the text of the caller and the list of the nodes.
#![cfg(unix)]

use jstrict::{Document, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr,
    sync::OnceLock,
};

/// An allocator whose blocks end at a page that cannot be read.
struct GuardedPages;

#[global_allocator]
static ALLOCATOR: GuardedPages = GuardedPages;

/// The size of a page.
fn page() -> usize {
    static PAGE: OnceLock<usize> = OnceLock::new();
    *PAGE.get_or_init(|| {
        #[expect(unsafe_code, reason = "asks the system")]
        // SAFETY: `sysconf` has no conditions for a name that it knows.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        usize::try_from(page).unwrap_or(0x1_0000)
    })
}

/// The bytes of the pages that hold a block of `layout`, without the page behind them.
fn readable(layout: Layout) -> usize {
    layout.size().next_multiple_of(page())
}

/// The bytes in front of the block in its pages. The block ends at the end of the pages, or as close to it as its alignment
/// allows.
fn in_front(layout: Layout) -> usize {
    (readable(layout) - layout.size()) / layout.align() * layout.align()
}

/// Whether the block gets pages of its own. The few that ask for more than a page as their alignment come from the system.
fn is_guarded(layout: Layout) -> bool {
    layout.size() > 0 && layout.align() <= page()
}

#[expect(unsafe_code, reason = "an allocator is unsafe to write")]
// SAFETY: a block has the size and the alignment of its layout, belongs to nobody else, and stays until it is given back.
unsafe impl GlobalAlloc for GuardedPages {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !is_guarded(layout) {
            // SAFETY: the caller keeps the conditions of `alloc`.
            return unsafe { System.alloc(layout) };
        }
        let readable = readable(layout);
        // SAFETY: a new mapping at a place that the system chooses touches no other memory.
        let pages = unsafe {
            libc::mmap(
                ptr::null_mut(),
                readable + page(),
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if pages == libc::MAP_FAILED {
            return ptr::null_mut();
        }
        // SAFETY: the mapping has one page more than `readable`.
        let guard = unsafe { pages.byte_add(readable) };
        // SAFETY: the page belongs to the new mapping, and nobody uses it.
        if unsafe { libc::mprotect(guard, page(), libc::PROT_NONE) } != 0 {
            return ptr::null_mut();
        }
        // SAFETY: the block lies in the pages that can be read.
        unsafe { pages.byte_add(in_front(layout)) }.cast()
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if !is_guarded(layout) {
            // SAFETY: the system gave this block for the same layout.
            unsafe { System.dealloc(block, layout) };
            return;
        }
        // SAFETY: `alloc` placed the block so many bytes behind the start of its mapping.
        let pages = unsafe { block.sub(in_front(layout)) };
        // SAFETY: the mapping belongs to this block alone.
        unsafe { libc::munmap(pages.cast(), readable(layout) + page()) };
    }
}

/// Whether the parser takes `text`, which ends in front of a page that cannot be read.
fn accepts(text: &str) -> bool {
    let text: Box<[u8]> = text.as_bytes().into();
    let accepts = Document::parse(&text).is_ok();
    assert_eq!(Value::parse(&text).is_ok(), accepts, "{text:x?}");
    // This buffer has no room, so the parser moves it into one that ends at a page too.
    assert_eq!(Document::parse_owned(text).is_ok(), accepts);
    accepts
}

#[test]
fn a_block_ends_at_the_end_of_a_page() {
    for size in [1, 15, 1000, 70_000] {
        let block = vec![1_u8; size];
        assert_eq!((block.as_ptr().addr() + size) % page(), 0);
    }
}

/// The start of a text moves against the blocks of the scans with its length, so every token is read at each of 64 offsets.
#[test]
fn no_text_is_read_past_its_end() {
    let complete = [
        "null",
        "false",
        "-12.75e+10",
        "123456789012345678",
        "\"\"",
        r#""0123456789abcdef0123456789abcdef""#,
        r#""\u00e9\ud834\udd1e\n""#,
        "\"\u{e9}\u{4e2d}\u{1f600}\"",
        r#"{"0123456789abcdef0":{"a":[]}}"#,
        "[1,\"a\",{}]",
    ];
    for token in complete {
        for offset in 0..64 {
            let spaces = " ".repeat(offset);
            assert!(accepts(&format!("{spaces}{token}")), "{token} at {offset}");
            assert!(accepts(&format!("{token}{spaces}")), "{token} in front of {offset}");
            assert!(accepts(&format!("[\"{}\",{token}]", "a".repeat(offset))), "{token} at {offset}");
            for (length, _) in token.char_indices() {
                let (beginning, _) = token.split_at(length);
                accepts(&format!("{spaces}{beginning}"));
            }
        }
    }
}

/// The list of the nodes grows, and each new block ends at such a page too.
#[test]
fn many_nodes_are_written_in_their_blocks() {
    for count in [1, 7, 8, 9, 100, 5_000] {
        assert!(accepts(&("[".repeat(count) + &"]".repeat(count))));
        assert!(accepts(&format!("[{}0]", "0,".repeat(count))));
        assert!(accepts(&format!("[{}0]", "\"\\n\",".repeat(count))));
    }
}
