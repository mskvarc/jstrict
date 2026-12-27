//! Finds the first duplicate key of a text, for a caller who doesn't accept any.
//!
//! This is a separate pass over the nodes, so the parser core doesn't pay for it. If a text has a fault, the pass still
//! runs on what comes before it, because a duplicate key there comes first in the order of the text.

#[cfg(test)]
mod tests;

use crate::{
    document::{Node, NodeKind, ROOT, Table},
    index::Index,
    memory::{self, NoMemory},
    same_text::is_same,
};
use alloc::vec::Vec;

/// A key that an object has twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Duplicate {
    /// The key of the first member that has it.
    pub(super) first: Node,
    /// The key of the second one.
    pub(super) second: Node,
}

/// The number of keys from which an object gets an index for this search.
///
/// Every key is looked up once here, so an index pays off much earlier than for a caller who only reads some of them.
/// With long keys it pays off at fewer members than with short ones, and this number is in between.
const SEARCH_INDEXED_FROM: usize = 16;

/// Returns the first key in the text `source` that an earlier member of the same object already has. The nodes of the
/// text are in `table`. Fails if there's no memory for the search.
pub(super) fn first(source: &str, table: &Table) -> Result<Option<Duplicate>, NoMemory> {
    first_by(table, |key| table.key(source, key))
}

/// Returns the first key in `table` that an earlier member of the same object already has. `text` returns the text of a
/// key. Fails if there's no memory for the search. This is separate from [`first`] for a test that counts how many keys
/// are read.
fn first_by<'t>(table: &Table, text: impl Fn(Node) -> &'t str) -> Result<Option<Duplicate>, NoMemory> {
    let mut found: Option<Duplicate> = None;
    let mut keys = Vec::new();
    for (object, node) in table.subtree(ROOT) {
        // An object inside another one can have a duplicate key that comes before the one of the outer object. An
        // object that starts after the duplicate key can't.
        if found.is_some_and(|found| found.second.start < node.start) {
            break;
        }
        if node.kind() == NodeKind::Object {
            keys.clear();
            keys.try_reserve_exact(table.children(object).ok_or(NoMemory)?)?;
            // An object that's still open doesn't say how many members it has.
            for (_, key) in table.keys(object) {
                memory::push(&mut keys, key)?;
            }
            if let Some(other) = in_object(&keys, &text)?
                && found.is_none_or(|found| other.second.start < found.second.start)
            {
                found = Some(other);
            }
        }
    }
    Ok(found)
}

/// Returns the first duplicate among the keys of one object.
fn in_object<'t>(keys: &[Node], text: impl Fn(Node) -> &'t str) -> Result<Option<Duplicate>, NoMemory> {
    let pair = if keys.len() < SEARCH_INDEXED_FROM {
        let mut texts = [""; SEARCH_INDEXED_FROM];
        for (slot, key) in texts.iter_mut().zip(keys) {
            *slot = text(*key);
        }
        let earlier = |position: usize, key: &str| texts.iter().take(position).position(|other| is_same(other, key));
        let mut numbered = texts.iter().enumerate().take(keys.len());
        numbered.find_map(|(position, key)| Some((earlier(position, key)?, position)))
    } else {
        let index = Index::try_new(keys.iter().map(|key| text(*key)), |position| keys.get(position).map(|key| text(*key)))?;
        let pairs = (0..keys.len()).filter_map(|position| Some((position, index.following(position)?)));
        pairs.min_by_key(|(_, second)| *second)
    };
    let node = |position: usize| keys.get(position).copied();
    Ok(pair.and_then(|(first, second)| {
        Some(Duplicate {
            first: node(first)?,
            second: node(second)?,
        })
    }))
}
