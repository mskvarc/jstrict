//! All the positions at which a block has a byte that can't be in a string as it is, and not only the first one.

use core::num::NonZero;

/// These positions in a block of 16 bytes, from first to last.
///
/// Code that writes a string needs all of them. If it only had the first one, it would have to read the block again
/// from after that byte, and that read would have to wait until the position is known.
///
/// Each position comes once, and they come in ascending order, no matter how a kernel has made the marks. Code that
/// cuts a block at these positions relies on that.
#[derive(Clone, Debug)]
pub(crate) struct Stops<const WIDTH: usize> {
    /// One bit for each remaining position. The bit for the byte at `position` is `1 << (position * WIDTH)`.
    marks: u64,
}

impl<const WIDTH: usize> Stops<WIDTH> {
    /// The marks of a block in which every byte has one.
    const ALL: u64 = {
        let (mut marks, mut position) = (0, 0);
        while position < 16 {
            marks |= 1 << (position * WIDTH);
            position += 1;
        }
        marks
    };

    /// Creates the positions from `marks`. Only the lowest of the bits of a byte counts, and the others are dropped.
    #[inline]
    pub(crate) fn new(marks: u64) -> Stops<WIDTH> {
        Stops { marks: marks & Self::ALL }
    }

    /// Returns the positions from `position` on, counted from there. `position` is at most 15.
    #[inline]
    pub(crate) fn behind(self, position: usize) -> Stops<WIDTH> {
        Stops {
            marks: self.marks >> (position * WIDTH),
        }
    }

    /// Returns the positions in the first `length` bytes. `length` is from 1 to 16.
    #[inline]
    pub(crate) fn within(self, length: usize) -> Stops<WIDTH> {
        Stops {
            marks: self.marks & (u64::MAX >> (64 - length * WIDTH)),
        }
    }
}

impl<const WIDTH: usize> Iterator for Stops<WIDTH> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        let marks = NonZero::new(self.marks)?;
        self.marks &= self.marks - 1;
        Some(marks.trailing_zeros() as usize / WIDTH)
    }
}
