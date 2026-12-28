//! Finds what is directly in an array or an object, in a text that's known to be JSON.
//!
//! Nothing here checks the text. In a text that isn't JSON the parts mean nothing, but they are always parts of it.
//!
//! A part is passed over without a look at what is in it. A string ends at the next quotation mark that isn't escaped,
//! and a container at the first closing bracket that leaves none open, not counting those in strings. So 64 bytes at a
//! time become four words with one bit for each byte: the quotation marks, the backslashes, and the brackets of each
//! direction. The rest is arithmetic on these words.
//!
//! [`Children`] keeps the words of the last 64 bytes. Most parts are shorter than that, so several of them come out of
//! the same words, and each byte of the container is loaded once, however many parts it has.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

#[cfg(test)]
mod tests;

use crate::scan::{
    at_best_level,
    level::{Level, Task},
    skip::block,
    structure::Marks,
};

/// The number of bytes that are looked at together.
const BLOCK: usize = 64;

/// A part of a container: an item, a key or the value of a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Child<'t> {
    /// The part as it's written.
    pub(crate) text: &'t str,
    /// Whether it's a string that has an escape.
    pub(crate) has_escape: bool,
}

/// A walk through the parts of a container, in order. Keys and values are parts by themselves.
#[derive(Clone, Copy)]
pub(crate) struct Children<'t> {
    /// The container.
    text: &'t str,
    /// The offset behind the last part, or that of the first byte after the opening bracket.
    at: usize,
    /// The offset behind the last block that was looked at.
    seen: usize,
    /// The marks of that block. Quotation marks count only without a backslash that escapes them, and brackets only
    /// outside of strings.
    marks: Marks,
    /// Where the block has ended with regard to strings.
    strings: Strings,
}

impl<'t> Children<'t> {
    /// Starts in front of the first part of `container`, whose first byte is its opening bracket.
    #[inline]
    pub(crate) fn of(container: &'t str) -> Children<'t> {
        Children {
            text: container,
            at: 1,
            seen: 0,
            marks: Marks::NONE,
            strings: Strings::OUTSIDE,
        }
    }

    /// Returns the next item of an array, or `None` at the closing bracket.
    #[inline]
    pub(crate) fn item(&mut self) -> Option<Child<'t>> {
        let (start, first) = self.first_byte(b',')?;
        if first == b']' {
            self.at = self.text.len();
            return None;
        }
        self.value(start, first)
    }

    /// Returns the next key of an object and its value, or `None` at the closing bracket.
    #[inline]
    pub(crate) fn member(&mut self) -> Option<(Child<'t>, Child<'t>)> {
        let (start, first) = self.first_byte(b',')?;
        if first == b'}' {
            self.at = self.text.len();
            return None;
        }
        let (end, has_escape) = self.end_of_string(start);
        let key = self.child(start, end, has_escape)?;
        let (start, first) = self.first_byte(b':')?;
        Some((key, self.value(start, first)?))
    }

    /// Returns the offset of the next part and its first byte. In front of it are `separator` and whitespace.
    #[inline(always)]
    fn first_byte(&self, separator: u8) -> Option<(usize, u8)> {
        let mut at = self.at;
        loop {
            let byte = *self.text.as_bytes().get(at)?;
            if byte > b' ' && byte != separator {
                return Some((at, byte));
            }
            at += 1;
        }
    }

    /// Returns the value at `start`, whose first byte is `first`.
    #[inline(always)]
    fn value(&mut self, start: usize, first: u8) -> Option<Child<'t>> {
        let (end, has_escape) = match first {
            b'"' => self.end_of_string(start),
            b'[' | b'{' => (self.end_of_container(start), false),
            _ => (self.end_of_scalar(start), false),
        };
        self.child(start, end, has_escape)
    }

    /// Returns the part from `start` to `end`, and goes on behind it.
    #[inline(always)]
    fn child(&mut self, start: usize, end: usize, has_escape: bool) -> Option<Child<'t>> {
        self.at = end;
        let text = self.text.get(start..end)?;
        Some(Child { text, has_escape })
    }

    /// Returns the offset behind the number or the literal at `start`. Its first byte always belongs to it, so that the
    /// walk goes on whatever the text is.
    #[inline(always)]
    fn end_of_scalar(&self, start: usize) -> usize {
        let rest = self.text.as_bytes().get(start + 1..).unwrap_or_default();
        let length = rest.iter().position(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}'));
        length.map_or(self.text.len(), |length| start + 1 + length)
    }

    /// Returns the offset behind the string at `start`, and whether it has an escape.
    #[inline(always)]
    fn end_of_string(&mut self, start: usize) -> (usize, bool) {
        let mut later = self.later(start);
        let mut has_escape = false;
        loop {
            let (quotes, backslashes) = (self.marks.quotes & later, self.marks.backslashes & later);
            if quotes != 0 {
                let before = (quotes & quotes.wrapping_neg()) - 1;
                return (self.offset(quotes), has_escape || backslashes & before != 0);
            }
            has_escape |= backslashes != 0;
            if self.seen >= self.text.len() {
                return (self.text.len(), has_escape);
            }
            at_best_level(NextBlock(self));
            later = u64::MAX;
        }
    }

    /// Returns the offset behind the array or the object at `start`.
    #[inline(always)]
    fn end_of_container(&mut self, start: usize) -> usize {
        let later = self.later(start);
        let mut open = 1;
        match self.end_in_this_block(later, &mut open) {
            Some(end) => end,
            None => at_best_level(EndOfContainer { children: self, open }),
        }
    }

    /// Goes through the brackets of the block that `later` has a bit for, with `open` open in front of them. Returns the
    /// offset behind the one that leaves none open, or `None` if that isn't in this block, and then `open` counts those
    /// behind it.
    #[inline(always)]
    fn end_in_this_block(&self, later: u64, open: &mut usize) -> Option<usize> {
        let Marks { opening, closing, .. } = self.marks;
        let mut brackets = (opening | closing) & later;
        while brackets != 0 {
            let first = brackets & brackets.wrapping_neg();
            // One more or one less, without a jump that the CPU would have to predict.
            *open = (*open + 1).wrapping_sub(2 * usize::from(closing & first != 0));
            if *open == 0 {
                return Some(self.offset(brackets));
            }
            brackets ^= first;
        }
        None
    }

    /// Returns the offset behind the first byte that `marks` has a bit for, in this block.
    #[inline(always)]
    fn offset(&self, marks: u64) -> usize {
        let behind = (self.seen - BLOCK) + marks.trailing_zeros() as usize + 1;
        behind.min(self.text.len())
    }

    /// Makes the block with the byte at `start` the current one, and returns a bit for each byte of it behind that one.
    #[inline(always)]
    fn later(&mut self, start: usize) -> u64 {
        while self.seen <= start {
            at_best_level(NextBlock(self));
        }
        (u64::MAX << (start % BLOCK)) << 1
    }

    /// Looks at the next block. Behind the end of the text it has no marks.
    #[inline(always)]
    fn load<L: Level>(&mut self, level: L) {
        let marks = level.marks_in_64(block(self.text.as_bytes(), self.seen, &mut [0; BLOCK]));
        self.marks = self.strings.without_strings(marks);
        self.seen += BLOCK;
    }
}

/// Looks at the next block.
struct NextBlock<'c, 't>(&'c mut Children<'t>);

impl Task for NextBlock<'_, '_> {
    type Answer = ();

    #[inline(always)]
    fn at<L: Level>(self, level: L) {
        let NextBlock(children) = self;
        children.load(level);
    }
}

/// Finds the end of a container that isn't in the current block.
struct EndOfContainer<'c, 't> {
    /// The walk. Its current block has been looked at.
    children: &'c mut Children<'t>,
    /// The number of brackets that are open behind that block.
    open: usize,
}

impl Task for EndOfContainer<'_, '_> {
    type Answer = usize;

    #[inline(always)]
    fn at<L: Level>(self, level: L) -> usize {
        let EndOfContainer { children, mut open } = self;
        while children.seen < children.text.len() {
            children.load(level);
            let Marks { opening, closing, .. } = children.marks;
            let closed = closing.count_ones() as usize;
            if closed < open {
                // With too few closing brackets, the container can't end here.
                open = open + opening.count_ones() as usize - closed;
            } else if let Some(end) = children.end_in_this_block(u64::MAX, &mut open) {
                return end;
            }
        }
        children.text.len()
    }
}

/// Where a walk through the blocks of a text is with regard to its strings.
#[derive(Clone, Copy)]
struct Strings {
    /// All bits are set if the last block has ended inside of a string.
    inside: u64,
    /// 1 if the last block has ended with a backslash that starts an escape.
    escaped: u64,
}

impl Strings {
    /// The start of a text.
    const OUTSIDE: Strings = Strings { inside: 0, escaped: 0 };

    /// Takes away the escaped quotation marks of the next block, and the brackets that are in a string.
    #[inline(always)]
    fn without_strings(&mut self, marks: Marks) -> Marks {
        let quotes = marks.quotes & !self.escaped(marks.backslashes);
        // Each step doubles how far a quotation mark reaches. In the end a bit is set if there's an odd number of them up
        // to its own position.
        let mut inside = quotes;
        for reach in [1, 2, 4, 8, 16, 32] {
            inside ^= inside << reach;
        }
        inside ^= self.inside;
        self.inside = if inside >> 63 == 1 { u64::MAX } else { 0 };
        Marks {
            quotes,
            backslashes: marks.backslashes,
            opening: marks.opening & !inside,
            closing: marks.closing & !inside,
        }
    }

    /// Marks the bytes of the next block that come right after a backslash that starts an escape.
    #[inline(always)]
    fn escaped(&mut self, backslashes: u64) -> u64 {
        let mut escaped = self.escaped;
        let mut left = backslashes & !escaped;
        self.escaped = 0;
        while left != 0 {
            let first = left & left.wrapping_neg();
            escaped |= first << 1;
            self.escaped = first >> 63;
            left &= !(first | first << 1);
        }
        escaped
    }
}
