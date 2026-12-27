//! A value goes to its output while it is written, so a writer needs little memory, whatever the length of the text is.

use std::{
    fmt::{self, Write as _},
    io,
};

use jstrict::{Document, Format, Value};

use crate::allocator::{held, holding_at_most};

/// Counts the bytes that it gets, and keeps none.
struct Length(usize);

impl fmt::Write for Length {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        self.0 += piece.len();
        Ok(())
    }
}

/// Afterwards nothing of the memory is left on the thread.
#[test]
fn a_writer_needs_little_memory_and_keeps_none() -> io::Result<()> {
    const MEBIBYTE: usize = 1 << 20;
    let numbers = format!("[{}0]", "0,".repeat(MEBIBYTE / 2));
    let escapes = format!("[\"{}\", 1]", r"\n".repeat(MEBIBYTE / 2));
    let letters = format!("[\"{}\", 1]", "a".repeat(16 * MEBIBYTE));
    for text in [numbers, escapes, letters] {
        let (value, document) = (Value::parse(&text), Document::parse(&text));
        let (Ok(value), Ok(document)) = (value, document) else {
            panic!("both texts are JSON");
        };
        let before = held();
        // An `io::Write` gets up to 64 KiB at once, and while the list for them grows there are two.
        holding_at_most(2 * 64 * 1024, || {
            for json in [value.format(&Format::compact()), document.root().format(&Format::compact())] {
                let mut length = Length(0);
                assert!(write!(length, "{json}").is_ok() && length.0 > MEBIBYTE);
            }
            value.write_to(io::sink(), &Format::pretty())?;
            document.root().write_to(io::sink(), &Format::pretty())
        })?;
        assert_eq!(held(), before);
    }
    Ok(())
}
