//! Builds the path from the root of a text to the position where it breaks off, as a JSON Pointer (RFC 6901).

use crate::{
    document::{Children, NodeKind, ROOT, Table, TableBuilder},
    pointer,
};
use alloc::string::String;
use core::iter;

impl TableBuilder {
    /// Returns the path of whatever is still incomplete where the text `source` breaks off. If that's an array, the
    /// number of items it has before that position comes with it.
    ///
    /// After a key it's the path of the member, until its value is complete. Anywhere else it's the path of the
    /// innermost array or object that is open, or of the whole text.
    pub(crate) fn path_to_end(self, source: &str) -> (String, Option<usize>) {
        let target = self.unfinished().unwrap_or(ROOT);
        let table = self.cut_off();
        (table.path_to(source, target), table.count_items(target))
    }

    /// Returns the path of the last value that has started in the text `source`, or of the whole text if none has.
    pub(crate) fn path_to_last(self, source: &str) -> String {
        let last = self.last().unwrap_or(ROOT);
        self.cut_off().path_to(source, last)
    }
}

impl Table {
    /// Returns the path of the node `target` in the text `source`. A key has the path of its member. This takes time
    /// linear in what comes before the node, and doesn't recurse.
    fn path_to(&self, source: &str, target: u32) -> String {
        let mut path = String::new();
        let mut around = ROOT;
        while around < target {
            let Some(next) = self.push_step(&mut path, source, around, target) else {
                break;
            };
            around = next;
        }
        path
    }

    /// Appends one step to `path`, from the container `around` to the child that `target` is or is inside of, and
    /// returns the number of that child's node.
    fn push_step(&self, path: &mut String, source: &str, around: u32, target: u32) -> Option<u32> {
        let container = self.node(around)?;
        let mut children = Children::of(container, around);
        if container.kind() == NodeKind::Object {
            // The value after the last key can be missing. Then the key is the node we're looking for.
            let is_there = |key: u32| self.after(key + 1).is_none_or(|after| target < after);
            let key = iter::from_fn(|| children.next_key(self)).find(|&key| is_there(key))?;
            pointer::push_key(path, self.key(source, self.node(key)?));
            return Some(key + 1);
        }
        let mut items = iter::from_fn(|| children.next_child(self)).enumerate();
        let (index, (item, _)) = items.find(|(_, (item, node))| target < node.after(*item))?;
        pointer::push_index(path, index);
        Some(item)
    }

    /// Returns how many items `array` has, even if the text ends inside it, or `None` if it isn't an array.
    fn count_items(&self, array: u32) -> Option<usize> {
        let node = self.node(array).filter(|node| node.kind() == NodeKind::Array)?;
        let mut items = Children::of(node, array);
        Some(iter::from_fn(|| items.next_child(self)).count())
    }
}
