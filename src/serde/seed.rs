//! Reads a text with a seed, which is how every type is read from a text.
//!
//! A type alone is the seed `PhantomData`, so [`from_str`](crate::from_str) goes through here too.

use crate::{
    document::Document,
    error::Error,
    serde::{deserializer::Deserializer, from_text},
};
use serde_core::de::DeserializeSeed;

/// Reads a JSON text with a seed of serde, which can hand your type something that isn't in the text.
///
/// ```
/// use serde::{Deserialize, Deserializer, de::DeserializeSeed};
/// use std::collections::BTreeMap;
///
/// /// Reads the number of a room as its name.
/// #[derive(Clone, Copy)]
/// struct Room<'a> {
///     names: &'a BTreeMap<u32, String>,
/// }
///
/// impl<'de> DeserializeSeed<'de> for Room<'_> {
///     type Value = Option<String>;
///
///     fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<Option<String>, D::Error> {
///         let number = u32::deserialize(json)?;
///         Ok(self.names.get(&number).cloned())
///     }
/// }
///
/// let names = BTreeMap::from([(7, "Kitchen".to_string())]);
/// let room = jstrict::from_str_seed("7", Room { names: &names })?;
/// assert_eq!(room.as_deref(), Some("Kitchen"));
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// It's as fast as [`from_str`](crate::from_str), because it doesn't build a [`Document`] either. Every call clones
/// the seed once, even if nothing is wrong with the text. So let the seed borrow what it knows, as `Room` does. The
/// value can't borrow from the text. For one that does, or for a seed that you can't clone, parse a [`Document`] and
/// pass a [`Deserializer`] to the seed.
///
/// # Errors
///
/// The text isn't JSON, or it doesn't fit the type. Either way the error has the location in the text. To find it, a
/// clone of the seed reads the text a second time. So if something is wrong, a seed that counts or records something
/// behind a reference does it twice.
pub fn from_str_seed<T, S>(text: &str, seed: S) -> Result<T, Error>
where
    S: for<'de> DeserializeSeed<'de, Value = T> + Clone,
{
    match from_text::read_str(text, seed.clone()) {
        Some(value) => Ok(value),
        None => Deserializer::new(&Document::parse(text)?).feed(seed),
    }
}

/// Reads the bytes of a JSON text with a seed of serde, as [`from_str_seed`] does.
///
/// ```
/// use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, SeqAccess, Visitor};
/// use std::fmt;
///
/// /// Counts the items of a list and refuses one with more than this many.
/// #[derive(Clone, Copy)]
/// struct AtMost(usize);
///
/// impl<'de> DeserializeSeed<'de> for AtMost {
///     type Value = usize;
///
///     fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<usize, D::Error> {
///         json.deserialize_seq(self)
///     }
/// }
///
/// impl<'de> Visitor<'de> for AtMost {
///     type Value = usize;
///
///     fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
///         write!(f, "a list of at most {} items", self.0)
///     }
///
///     fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<usize, A::Error> {
///         let mut count = 0;
///         while items.next_element::<IgnoredAny>()?.is_some() {
///             count += 1;
///             if count > self.0 {
///                 return Err(A::Error::custom("the list is too long"));
///             }
///         }
///         Ok(count)
///     }
/// }
///
/// let body: &[u8] = b"[10, 20, 30]";
/// assert_eq!(jstrict::from_slice_seed(body, AtMost(3))?, 3);
/// assert!(jstrict::from_slice_seed(body, AtMost(2)).is_err());
/// # Ok::<(), jstrict::Error>(())
/// ```
///
/// # Errors
///
/// The text isn't JSON, or it doesn't fit the type. Either way the error has the location in the text. As with
/// [`from_str_seed`], a clone of the seed then reads the text a second time.
pub fn from_slice_seed<T, S>(text: &[u8], seed: S) -> Result<T, Error>
where
    S: for<'de> DeserializeSeed<'de, Value = T> + Clone,
{
    match from_text::read(text, seed.clone()) {
        Some(value) => Ok(value),
        None => Deserializer::new(&Document::parse(text)?).feed(seed),
    }
}
