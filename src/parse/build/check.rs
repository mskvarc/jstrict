//! Checks the grammar of a text without building anything.
//!
//! When a container ends, the parser asks which one is around it. So this remembers the kind of every open container,
//! in one bit each. Up to 64 levels that takes no allocation.

use crate::{
    document::Decoded,
    kind::Container,
    memory::{self, NoMemory},
    parse::build::{Build, Innermost, Refusal},
};
use alloc::vec::Vec;

/// The number of levels whose kinds fit into one `u64`.
const LEVELS: usize = u64::BITS as usize;

/// A [`Build`] that keeps nothing of what it receives.
#[derive(Default)]
pub(in crate::parse) struct Check {
    /// The number of open containers.
    depth: usize,
    /// The kinds of the innermost open containers, up to [`LEVELS`] of them. The innermost one is in the lowest bit,
    /// and an object is 1.
    innermost: u64,
    /// The kinds of all the others, in groups of [`LEVELS`].
    outer: Vec<u64>,
    /// The buffer that a string with an escape is decoded into. It's cleared after every string, because nobody needs
    /// the text.
    decoded: Decoded,
}

impl Check {
    /// Remembers a container that opens.
    #[inline]
    fn push(&mut self, container: Container) -> Result<(), NoMemory> {
        if self.depth.is_multiple_of(LEVELS) && self.depth > 0 {
            memory::push(&mut self.outer, self.innermost)?;
        }
        self.depth += 1;
        self.innermost = self.innermost << 1 | u64::from(container == Container::Object);
        Ok(())
    }

    /// Forgets the innermost container, and returns the one around it.
    #[inline]
    fn pop(&mut self) -> Option<Container> {
        self.depth = self.depth.checked_sub(1)?;
        self.innermost >>= 1;
        if self.depth.is_multiple_of(LEVELS) {
            self.innermost = self.outer.pop()?;
        }
        Some(if self.innermost & 1 == 1 { Container::Object } else { Container::Array })
    }
}

impl Build for Check {
    #[inline]
    fn null(&mut self, _start: usize, _end: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline]
    fn bool(&mut self, _bool: bool, _start: usize, _end: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline]
    fn number(&mut self, _start: usize, _end: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline]
    fn string(&mut self, _start: usize, _end: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline]
    fn escaped_string(&mut self, _decoded: u32, _start: usize, _end: usize) -> Result<(), NoMemory> {
        self.decoded.clear();
        Ok(())
    }

    #[inline]
    fn key(&mut self, _start: usize, _end: usize) -> Result<(), NoMemory> {
        Ok(())
    }

    #[inline]
    fn escaped_key(&mut self, _decoded: u32, _start: usize, _end: usize) -> Result<(), NoMemory> {
        self.decoded.clear();
        Ok(())
    }

    #[inline]
    fn open(&mut self, innermost: &mut Innermost, container: Container, _start: usize) -> Result<(), Refusal> {
        self.push(container)?;
        innermost.enter(Some(container), 0);
        Ok(())
    }

    #[inline]
    fn close(&mut self, innermost: &mut Innermost, _end: usize) -> Result<(), NoMemory> {
        // The number of children is only used in messages. All that's known about it here is that one child has just
        // ended.
        innermost.enter(self.pop(), 1);
        Ok(())
    }

    #[inline]
    fn decoded(&mut self) -> &mut Decoded {
        &mut self.decoded
    }
}

#[cfg(test)]
mod tests {
    use crate::{kind::Container, parse::build::check::Check};
    use alloc::vec::Vec;

    #[test]
    fn the_container_around_is_known_at_any_depth() {
        for depth in [0_usize, 1, 2, 63, 64, 65, 128, 129, 1_000] {
            let mut check = Check::default();
            // A pattern that no part of 64 levels repeats.
            let open: Vec<_> = (0..depth)
                .map(|level| if level * level % 7 < 3 { Container::Object } else { Container::Array })
                .collect();
            for &container in &open {
                check.push(container).unwrap();
            }
            for level in (0..depth).rev() {
                assert_eq!(check.pop(), level.checked_sub(1).map(|around| open[around]), "{level} of {depth}");
            }
            assert!(check.pop().is_none() && check.outer.is_empty());
        }
    }
}
