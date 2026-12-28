//! Steps over the whitespace in front of a token (RFC 8259 section 2).
//!
//! Where the next token starts depends on how long the whitespace is, so the CPU can't load the token before it knows
//! that. Counting the whitespace with vectors is no help, because the count takes longer to arrive than the loop over
//! single bytes takes, whose jumps the CPU predicts. But an indented text tells beforehand how long the next line
//! break with its indentation will be, as [`Indentation`] describes. So the token is loaded from where it should be,
//! and vectors check behind a predicted jump that nothing but the expected whitespace is in front of it.
//!
//! In a compact text there's no whitespace. So the first test is all that's inlined everywhere, and the rest is marked
//! as rare, which keeps it out of the way of the parser.

#![expect(clippy::inline_always, reason = "a call for each space or line would cost as much as the guess saves")]

#[cfg(test)]
mod tests;

use crate::{
    parse::source::{Byte, Place},
    scan,
};
use core::cell::Cell;

/// The most bytes of an indentation that are expected. Deeper lines are read without a guess.
const DEEPEST: u32 = 1 << 16;

/// What the lines of the text have looked like so far.
#[derive(Clone, Copy, Debug)]
pub(in crate::parse) struct Indentation {
    /// How many bytes the last line was indented by.
    depth: u32,
    /// How many more it is one level further in.
    step: u32,
    /// The byte that the indentation is made of, a space or a tab.
    fill: u8,
}

/// The level of the next line, compared with the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::parse) enum Turn {
    /// One level further in, as after an opening bracket.
    In,
    /// The same level, as after a comma.
    Same,
    /// One level further out, as in front of a closing bracket.
    Out,
}

impl Indentation {
    /// The state at the start of a text. The first line that doesn't fit corrects it.
    pub(in crate::parse) const START: Indentation = Indentation { depth: 0, step: 2, fill: b' ' };

    /// How many bytes the next line should be indented by. A line further out than the first one gives a number that no line
    /// has.
    #[inline(always)]
    fn guess(self, turn: Turn) -> u32 {
        match turn {
            Turn::In => self.depth.wrapping_add(self.step),
            Turn::Same => self.depth,
            Turn::Out => self.depth.wrapping_sub(self.step),
        }
    }
}

impl<'a> Place<'a> {
    /// Returns the first byte of the next token, which is at this place or after whitespace. If the token has a line of
    /// its own, `turn` is the level of that line, compared with the last one in `lines`.
    #[inline(always)]
    pub(in crate::parse) fn token_on_line(self, turn: Turn, lines: &Cell<Indentation>) -> Byte<'a> {
        let byte = Byte::at(self);
        if byte.value > b' ' {
            return byte;
        }
        rare();
        Byte::at(byte.token_behind_line(turn, lines))
    }

    /// Returns the first byte of the next item or member if a comma is here, with a line break or the token itself right
    /// behind it. Otherwise it returns `None`.
    ///
    /// One of the two is behind nearly every value, and one load is enough for both.
    #[inline(always)]
    pub(in crate::parse) fn token_behind_comma_on_line(self, lines: &Cell<Indentation>) -> Option<Byte<'a>> {
        let [comma, value] = *self.read();
        let place = Byte { place: self, value: comma }.behind();
        if [comma, value] == *b",\n" {
            let line_break = Byte { place, value: b'\n' };
            return Some(Byte::at(line_break.token_behind_line(Turn::Same, lines)));
        }
        (comma == b',' && value > b' ').then_some(Byte { place, value })
    }

    /// Returns the first byte of the token after a colon. Most writers put a single space there, or nothing.
    #[inline(always)]
    pub(in crate::parse) fn value_behind_colon(self) -> Byte<'a> {
        let byte = Byte::at(self);
        if byte.value > b' ' {
            return byte;
        }
        rare();
        Byte::at(byte.token_behind_space())
    }

    /// Like [`Place::token`], for when there may be something to skip.
    #[cold]
    #[inline(never)]
    pub(super) fn token_behind_whitespace(self) -> Byte<'a> {
        let mut byte = Byte::at(self);
        loop {
            // The compiler unrolls these steps, so the CPU learns for each one how often it's the last.
            for _ in 0..8 {
                if !matches!(byte.value, b' ' | b'\t' | b'\n' | b'\r') {
                    return byte;
                }
                byte = Byte::at(byte.behind());
            }
            byte = Byte::at(byte.place.behind_indentation());
        }
    }

    /// Skips eight spaces at a time, and returns the first place where fewer than eight follow.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    fn behind_indentation(self) -> Place<'a> {
        let mut place = self;
        while place.starts_with(b"        ") {
            // SAFETY: a space isn't a zero byte, and `PaddedText` has zero bytes right after the text, so all eight are
            // in the text.
            place = unsafe { place.add(8) };
        }
        place
    }

    /// Whether the byte `fill`, which isn't zero, comes next exactly `count` times.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    fn has(self, fill: u8, count: u32) -> bool {
        if count > DEEPEST {
            return false;
        }
        let (mut place, mut left) = (self, count as usize);
        while left >= 16 {
            if scan::repeated(place.read(), fill) < 16 {
                return false;
            }
            // SAFETY: `scan::repeated` promises that all 16 bytes are `fill`. That isn't a zero byte, and `PaddedText` has
            // zero bytes right after the text, so all of them are in the text.
            place = unsafe { place.add(16) };
            left -= 16;
        }
        scan::repeated(place.read(), fill) == left
    }
}

/// These return only the place of the token, and the caller loads its first byte. With both of them, the compiler keeps
/// the pair in memory where the ways meet, for compact texts too.
impl<'a> Byte<'a> {
    /// Returns the place of the next token, if this one is probably a single space in front of it.
    #[inline(always)]
    fn token_behind_space(self) -> Place<'a> {
        if self.value == b' ' {
            let next = self.behind();
            if Byte::at(next).value > b' ' {
                return next;
            }
        }
        self.place.token_behind_whitespace().place
    }

    /// Returns the place of the next token, if this one probably starts a line break or is a single space.
    ///
    /// Some writers put a space in front of a line break, after the comma.
    #[expect(unsafe_code, reason = "a step over bytes that are known needs no check")]
    #[inline(always)]
    fn token_behind_line(self, turn: Turn, lines: &Cell<Indentation>) -> Place<'a> {
        let mut line_break = self;
        if let b' ' | b'\r' = self.value {
            line_break = Byte::at(self.behind());
            if line_break.value > b' ' {
                return line_break.place;
            }
        }
        if line_break.value == b'\n' {
            let (line, last) = (line_break.behind(), lines.get());
            let depth = last.guess(turn);
            if line.has(last.fill, depth) {
                // SAFETY: `has` has found this many bytes that are `fill`, which is a space or a tab and not a zero byte. So
                // all of them are in the text.
                let token = unsafe { line.add(depth as usize) };
                if Byte::at(token).value > b' ' {
                    if turn != Turn::Same {
                        lines.set(Indentation { depth, ..last });
                    }
                    return token;
                }
            }
        }
        self.token_behind_unknown_line(turn, lines)
    }

    /// Returns the place of the next token after whitespace of any kind, and learns from it what the lines look
    /// like. Only the first line after an opening bracket tells how long a step is, because two brackets can close on one
    /// line.
    #[cold]
    #[inline(never)]
    fn token_behind_unknown_line(self, turn: Turn, lines: &Cell<Indentation>) -> Place<'a> {
        let last = lines.get();
        let (mut byte, mut depth, mut fill) = (self, 0_u32, last.fill);
        loop {
            match byte.value {
                b'\n' | b'\r' => depth = 0,
                blank @ (b' ' | b'\t') if blank == fill => depth += 1,
                blank @ (b' ' | b'\t') => (depth, fill) = (1, blank),
                _ => break,
            }
            byte = Byte::at(byte.behind());
        }
        let step = if turn == Turn::In { depth.abs_diff(last.depth) } else { last.step };
        lines.set(Indentation { depth, step, fill });
        byte.place
    }
}

/// Tells the compiler that what follows is rare, so that it keeps the registers for the other way.
#[cold]
#[inline(always)]
fn rare() {}
