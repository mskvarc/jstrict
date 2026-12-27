//! Passes the text of the writer on to an output that takes bytes.

use alloc::vec::Vec;
use core::fmt;
use std::io;

/// The most bytes that are held back for the output. A text of up to this length goes there in one call.
pub(crate) const LARGEST: usize = 64 * 1024;

/// An `io::Write` that text can be written to.
///
/// Each call of the output may be a system call, so the pieces of the writer are collected into larger ones.
pub(super) struct Output<W> {
    /// The output.
    out: W,
    /// The bytes that haven't gone to the output yet.
    waiting: Vec<u8>,
    /// The error of the output, because [`fmt::Error`] can't carry it.
    error: Option<io::Error>,
}

impl<W: io::Write> Output<W> {
    /// Creates an output that nothing has been written to yet.
    pub(super) fn new(out: W) -> Output<W> {
        Output {
            out,
            waiting: Vec::new(),
            error: None,
        }
    }

    /// Writes the bytes that are still waiting, unless something has failed. `written` is the result of the writer.
    /// After a failure this returns the error of the output, or an error of its own if the output had none, so that
    /// nobody takes part of a text for the whole.
    pub(super) fn finish(mut self, written: fmt::Result) -> io::Result<()> {
        match (written, self.error) {
            (Ok(()), None) => self.out.write_all(&self.waiting),
            (Ok(()) | Err(fmt::Error), Some(error)) => Err(error),
            (Err(error @ fmt::Error), None) => Err(io::Error::other(error)),
        }
    }

    /// Writes `text`, or holds it back until there's more.
    fn add(&mut self, text: &[u8]) -> io::Result<()> {
        if self.waiting.len() + text.len() > LARGEST {
            self.out.write_all(&self.waiting)?;
            self.waiting.clear();
        }
        if text.len() > LARGEST {
            return self.out.write_all(text);
        }
        let needed = self.waiting.len() + text.len();
        if needed > self.waiting.capacity() {
            self.waiting.reserve_exact((2 * needed).min(LARGEST) - self.waiting.len());
        }
        self.waiting.extend_from_slice(text);
        Ok(())
    }
}

impl<W: io::Write> fmt::Write for Output<W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.add(text.as_bytes()).map_err(|error| {
            self.error = Some(error);
            fmt::Error
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::write::output::Output;
    use alloc::vec::Vec;
    use core::fmt::{self, Write as _};
    use std::io;

    #[test]
    fn a_text_that_is_cut_off_is_an_error_and_is_not_written() {
        let mut bytes = Vec::new();
        let mut out = Output::new(&mut bytes);
        assert_eq!(out.write_str("[1,"), Ok(()));
        assert_eq!(out.finish(Err(fmt::Error)).map_err(|error| error.kind()), Err(io::ErrorKind::Other));
        assert_eq!(bytes, b"");
    }
}
