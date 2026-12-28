//! Writes the parts of a document whose source is compact already by a copy of it.
//!
//! Most texts that one program sends to another have no whitespace between their tokens, so they are what the writer
//! would write. Only a string with an escape can differ, because there are several ways to write a character. So the
//! source is copied from one of these strings to the next, and only the strings are written from their decoded text.

#[cfg(test)]
mod tests;

use crate::{
    document::{NodeRef, Table},
    write::buffer::{Buffer, ROOM},
};
use core::fmt;

/// An array or an object of a document whose source has no whitespace between its tokens.
pub(super) struct CompactSource<'a> {
    /// The container.
    container: NodeRef<'a>,
    /// Whether it has a string or a key with an escape.
    has_escape: bool,
}

impl<'a> CompactSource<'a> {
    /// Returns `container`, or `None` if there's whitespace between its tokens.
    pub(super) fn of(container: NodeRef<'a>) -> Option<CompactSource<'a>> {
        let has_escape = has_escape_and_no_whitespace(container.document().table(), container.number())?;
        Some(CompactSource { container, has_escape })
    }

    /// Writes the container as compact text.
    pub(super) fn write(&self, out: &mut dyn fmt::Write) -> fmt::Result {
        let (document, span) = (self.container.document(), self.container.span());
        let source = |start: usize, end: usize| document.source().get(start..end).ok_or(fmt::Error);
        if !self.has_escape {
            return out.write_str(source(span.start(), span.end())?);
        }
        let mut room = [0; ROOM];
        let (mut buffer, mut written) = (Buffer::new(&mut room), span.start());
        for string in document.table().nodes(self.container.number()).iter().filter(|node| node.has_escape()) {
            buffer = buffer.text(out, source(written, string.span().start())?)?;
            buffer = buffer.string(out, document.text(*string))?;
            written = string.span().end();
        }
        buffer.text(out, source(written, span.end())?)?.finish(out)
    }
}

/// Whether the value of `root` has a string or a key with an escape, or `None` if its source has whitespace between the
/// tokens.
///
/// In the source, the value takes up its tokens plus the whitespace between them. So if the tokens alone are that long,
/// there's no whitespace. This only reads the nodes, not the source.
fn has_escape_and_no_whitespace(table: &Table, root: u32) -> Option<bool> {
    let nodes = table.nodes(root);
    let outermost = nodes.first()?;
    // If a text has whitespace, there's usually some before or after the first child.
    if let [_, first, second, ..] = nodes
        && (first.start != outermost.start + 1 || !first.is_container() && second.start != first.end + 1)
    {
        return None;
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
    (length.wrapping_sub(1) == outermost.end - outermost.start).then_some(escapes != 0)
}
