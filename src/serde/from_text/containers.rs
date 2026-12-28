//! Goes through the items of an array and the members of an object while they're read.

#![expect(
    clippy::inline_always,
    reason = "these steps come between any two values, and most of them are known in advance inside of a visitor"
)]

use crate::{
    error::Error,
    parse::Next,
    serde::{
        depth::Depth,
        deserializer::key::{Key, Text},
        from_text::Reading,
    },
};
use core::marker::PhantomData;
use serde_core::{
    Deserialize,
    de::{DeserializeSeed, MapAccess, SeqAccess, Visitor},
};

/// Where the cursor is in a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Position {
    /// At the first item or key.
    Start,
    /// At the value of a member whose key was read.
    Value,
    /// In an item or a member, or at a fault. If a type can ask for more from here, it has caught the panic of that part or
    /// ignored an error.
    Inside,
    /// Right behind an item or a member.
    Behind,
    /// Right behind the container.
    End,
}

/// Shows the items of the array that starts here to a visitor. `depth` is the depth of the array.
///
/// Every step to an item becomes a part of the visitor, because a step takes less time than a call. This is for a type that
/// asks for a sequence, which is a list or a few items.
#[inline(always)]
pub(super) fn show_items<'a, V: Visitor<'a>>(reading: &mut Reading<'a>, depth: Depth, visitor: V) -> Result<V::Value, Error> {
    let Ok(depth) = depth.deeper() else { return Err(reading.give_up()) };
    let mut position = Position::after(reading.cursor.enter_array());
    let read = visitor.visit_seq(Items {
        reading,
        position: &mut position,
        depth,
    });
    Items {
        reading,
        position: &mut position,
        depth,
    }
    .end(read)
}

/// The same with a call for each step. This is for a type that gets an array without asking for one. All structs have code for
/// that with a step for each field, and it's hardly ever used.
#[inline(never)]
pub(super) fn show_items_to_any<'a, V: Visitor<'a>>(reading: &mut Reading<'a>, depth: Depth, visitor: V) -> Result<V::Value, Error> {
    let Ok(depth) = depth.deeper() else { return Err(reading.give_up()) };
    let mut position = Position::after(reading.cursor.enter_array());
    let mut items = Items {
        reading,
        position: &mut position,
        depth,
    };
    let read = visitor.visit_seq(Calls(&mut items));
    items.end(read)
}

/// Shows the members of the object that starts here to a visitor. `depth` is the depth of the object.
#[inline(always)]
pub(super) fn show_members<'a, V: Visitor<'a>>(reading: &mut Reading<'a>, depth: Depth, visitor: V) -> Result<V::Value, Error> {
    let Ok(depth) = depth.deeper() else { return Err(reading.give_up()) };
    let position = Position::after(reading.cursor.enter_object());
    let mut members = Members { reading, position, depth };
    match visitor.visit_map(&mut members) {
        Ok(read) if members.position == Position::End || members.next() == Next::Nothing => Ok(read),
        Ok(_) => Err(members.reading.give_up()),
        Err(error) => Err(members.reading.spoil(error)),
    }
}

impl Position {
    /// Where the cursor is after it has gone into a container.
    #[inline(always)]
    fn after(entered: Next) -> Position {
        if entered == Next::Nothing { Position::End } else { Position::Start }
    }
}

/// The items of an array that a visitor hasn't read yet.
struct Items<'r, 'a> {
    /// The text.
    reading: &'r mut Reading<'a>,
    /// Where in the array the cursor is.
    position: &'r mut Position,
    /// The depth of the items.
    depth: Depth,
}

impl Items<'_, '_> {
    /// Goes to the next item if there is one.
    #[inline(always)]
    fn next(&mut self) -> Next {
        match *self.position {
            Position::Behind => self.reading.cursor.next_item(),
            Position::Start => Next::Another,
            Position::End => Next::Nothing,
            Position::Value | Position::Inside => self.reading.stop(),
        }
    }

    /// Returns what a visitor has `read` if it has come to the end of the array.
    #[inline(always)]
    fn end<T>(mut self, read: Result<T, Error>) -> Result<T, Error> {
        match read {
            Ok(read) if *self.position == Position::End || self.next() == Next::Nothing => Ok(read),
            Ok(_) => Err(self.reading.give_up()),
            Err(error) => Err(self.reading.spoil(error)),
        }
    }
}

impl<'de> SeqAccess<'de> for Items<'_, 'de> {
    type Error = Error;

    #[inline(always)]
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        let next = self.next();
        *self.position = Position::Inside;
        match next {
            Next::Another => {}
            Next::Nothing => {
                *self.position = Position::End;
                return Ok(None);
            }
            Next::Fault => return Err(self.reading.give_up()),
        }
        let item = self.reading.part(seed, self.depth)?;
        *self.position = Position::Behind;
        Ok(Some(item))
    }

    #[inline(always)]
    fn next_element<T: Deserialize<'de>>(&mut self) -> Result<Option<T>, Error> {
        self.next_element_seed(PhantomData)
    }
}

/// The same items with a call for each step.
struct Calls<'i, 'r, 'a>(&'i mut Items<'r, 'a>);

impl<'de> SeqAccess<'de> for Calls<'_, '_, 'de> {
    type Error = Error;

    #[inline(never)]
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        self.0.next_element_seed(seed)
    }
}

/// The members of an object that a visitor hasn't read yet.
struct Members<'r, 'a> {
    /// The text.
    reading: &'r mut Reading<'a>,
    /// Where in the object the cursor is.
    position: Position,
    /// The depth of the values.
    depth: Depth,
}

impl Members<'_, '_> {
    /// Goes to the next key if there is one.
    #[inline(always)]
    fn next(&mut self) -> Next {
        match self.position {
            Position::Behind => self.reading.cursor.next_member(),
            Position::Start => Next::Another,
            Position::End => Next::Nothing,
            Position::Value => self.next_behind_value(),
            Position::Inside => self.reading.stop(),
        }
    }

    /// The same for a type that has read a key and doesn't want the value.
    #[cold]
    #[inline(never)]
    fn next_behind_value(&mut self) -> Next {
        if self.reading.skip().is_ok() {
            self.reading.cursor.next_member()
        } else {
            Next::Fault
        }
    }
}

impl<'de> MapAccess<'de> for Members<'_, 'de> {
    type Error = Error;

    #[inline(always)]
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        let next = self.next();
        self.position = Position::Inside;
        match next {
            Next::Another => {}
            Next::Nothing => {
                self.position = Position::End;
                return Ok(None);
            }
            Next::Fault => return Err(self.reading.give_up()),
        }
        let read = match self.reading.cursor.plain_key() {
            Some(key) => seed.deserialize(Key::new(Text::Plain(key), self.depth)),
            None => self.reading.other_key(seed, self.depth),
        };
        match read {
            Ok(key) => {
                self.position = Position::Value;
                Ok(Some(key))
            }
            Err(error) => Err(self.reading.spoil(error)),
        }
    }

    #[inline(always)]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        if self.position != Position::Value {
            return Err(self.reading.give_up());
        }
        self.position = Position::Inside;
        let value = self.reading.part(seed, self.depth)?;
        self.position = Position::Behind;
        Ok(value)
    }
}

impl<'a> Reading<'a> {
    /// Reads a key with an escape. Anything else that isn't a key without one is a fault.
    #[cold]
    #[inline(never)]
    fn other_key<K: DeserializeSeed<'a>>(&mut self, seed: K, depth: Depth) -> Result<K::Value, Error> {
        match self.cursor.key(&mut self.decoded) {
            Some(key) => seed.deserialize(Key::new(Text::Decoded(key), depth)),
            None => Err(self.give_up()),
        }
    }

    /// Ends a container for a type that asks for the next part from inside of the last one. Without an end, a type that
    /// ignores every error would ask again and again.
    #[cold]
    #[inline(never)]
    fn stop(&mut self) -> Next {
        self.give_up();
        Next::Nothing
    }
}
