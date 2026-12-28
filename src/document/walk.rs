//! A walk through the nodes of a value, in their order.

use crate::{
    document::{Document, Node, NodeRef},
    pointer,
};
use alloc::{string::String, vec::Vec};
use core::slice;

/// An array or an object that a walk is inside of.
#[derive(Clone, Copy)]
struct Open {
    /// The number of its node.
    number: u32,
    /// The number of the node after it.
    end: u32,
    /// How many of its children the walk has come to.
    children: u32,
}

/// Goes through a value and everything in it.
///
/// The nodes lie in the order of the walk, so a step goes to the next one, or to the one after it if that's a key. The
/// list of open containers is only for whoever asks where the walk is.
#[derive(Clone)]
pub(crate) struct NodeWalk<'a> {
    /// The document.
    document: &'a Document,
    /// The nodes that come next.
    rest: slice::Iter<'a, Node>,
    /// The number of the first of them.
    next: u32,
    /// The value that the last step has come to, before the first step and after the last one `None`.
    last: Option<u32>,
    /// The containers around the next node, outermost first, and the ones that end in front of it.
    open: Vec<Open>,
}

impl<'a> NodeWalk<'a> {
    /// A walk through `value`.
    #[inline]
    pub(crate) fn new(value: NodeRef<'a>) -> NodeWalk<'a> {
        NodeWalk {
            document: value.document(),
            rest: value.document().table().nodes(value.number()).iter(),
            next: value.number(),
            last: None,
            open: Vec::new(),
        }
    }

    /// Goes to the next value and returns it, or `None` at the end.
    #[inline]
    pub(crate) fn step(&mut self) -> Option<NodeRef<'a>> {
        let Some(first) = self.rest.next() else {
            self.open.clear();
            self.last = None;
            return None;
        };
        while self.open.last().is_some_and(|innermost| innermost.end <= self.next) {
            self.open.pop();
        }
        if let Some(innermost) = self.open.last_mut() {
            innermost.children += 1;
        }
        let (node, number) = if first.is_key() {
            (self.rest.next()?, self.next + 1)
        } else {
            (first, self.next)
        };
        self.next = number + 1;
        self.last = Some(number);
        if node.is_container() && !node.is_empty(number) {
            self.open.push(Open {
                number,
                end: node.after(number),
                children: 0,
            });
        }
        Some(NodeRef::new(self.document, number))
    }

    /// The containers around the last value, outermost first.
    fn around(&self) -> &[Open] {
        match (self.last, self.open.split_last()) {
            // The last value itself, whose children come next.
            (Some(last), Some((innermost, around))) if innermost.number == last => around,
            _ => &self.open,
        }
    }

    /// Returns how many containers there are around the last value.
    pub(crate) fn depth(&self) -> usize {
        self.around().len()
    }

    /// Returns the key of the last value, or `None` if it's an item of an array or the one that the walk started with.
    pub(crate) fn key(&self) -> Option<&'a str> {
        self.key_of(self.last.filter(|_| !self.around().is_empty())?)
    }

    /// Returns the path from the value that the walk started with to the last one, as a JSON Pointer.
    pub(crate) fn path(&self) -> String {
        let around = self.around();
        let inner = around.iter().skip(1).map(|open| open.number).chain(self.last);
        let mut path = String::new();
        for (open, child) in around.iter().zip(inner) {
            match self.key_of(child) {
                Some(key) => pointer::push_key(&mut path, key),
                None => pointer::push_index(&mut path, open.children as usize - 1),
            }
        }
        path
    }

    /// Returns the key in front of `child`, which is in a container, or `None` if that's an array.
    #[inline]
    fn key_of(&self, child: u32) -> Option<&'a str> {
        let before = NodeRef::new(self.document, child.checked_sub(1)?);
        before.node().is_key().then(|| before.key_text())
    }
}
