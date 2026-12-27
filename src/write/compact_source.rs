//! Finds the parts of a document that can be written as a copy of their source.

#[cfg(test)]
mod tests;

use crate::document::Table;

/// Whether the source already has the value of `root` as compact text: without whitespace between its tokens, and
/// without an escape, because the writer might write that one differently.
///
/// In the source, the value takes up its tokens plus the whitespace between them. So if the tokens alone are that long,
/// there's no whitespace. This only reads the nodes, not the source.
pub(super) fn is_compact(table: &Table, root: u32) -> bool {
    let nodes = table.nodes(root);
    let Some(outermost) = nodes.first() else { return false };
    // If a text has whitespace, there's usually some before or after the first child.
    if let [_, first, second, ..] = nodes
        && (first.start != outermost.start + 1 || !first.is_container() && second.start != first.end + 1)
    {
        return false;
    }
    let (mut length, mut escapes) = (0_u32, 0_u32);
    for (number, node) in (root..).zip(nodes) {
        // Every node except the first has a bracket, a comma or a colon before it. That leaves the closing bracket of
        // each container, and the opening one if the container is empty.
        let own = node.end.wrapping_sub(node.start);
        let own = if node.is_container() { 1 } else { own };
        length = length.wrapping_add(1).wrapping_add(own).wrapping_add(u32::from(node.is_empty(number)));
        escapes |= u32::from(node.has_escape());
    }
    escapes == 0 && length.wrapping_sub(1) == outermost.end - outermost.start
}
