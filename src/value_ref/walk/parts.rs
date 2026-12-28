//! A walk through a value that holds its parts in lists.

use crate::{
    pointer,
    value_ref::{ArrayRefIter, ObjectRefIter, ValueRef, View},
};
use alloc::{string::String, vec::Vec};
use core::iter::Enumerate;

/// A container that the walk is inside of, with its remaining parts and the step to the one it returned last.
#[derive(Clone)]
enum Open<'a> {
    /// An array.
    Array {
        /// The remaining items.
        items: Enumerate<ArrayRefIter<'a>>,
        /// The index of the last one, counted from 0.
        last: usize,
    },
    /// An object.
    Object {
        /// The remaining members.
        members: ObjectRefIter<'a>,
        /// The key of the last one.
        last: &'a str,
    },
}

impl<'a> Open<'a> {
    /// The container `value` before its first part, or `None` if it isn't a container.
    fn of(value: ValueRef<'a>) -> Option<Open<'a>> {
        match value.view() {
            View::Array(items) => Some(Open::Array {
                items: items.iter().enumerate(),
                last: 0,
            }),
            View::Object(members) => Some(Open::Object {
                members: members.iter(),
                last: "",
            }),
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) => None,
        }
    }

    /// The next part.
    fn advance(&mut self) -> Option<ValueRef<'a>> {
        match self {
            Open::Array { items, last } => {
                let (index, item) = items.next()?;
                *last = index;
                Some(item)
            }
            Open::Object { members, last } => {
                let (key, value) = members.next()?;
                *last = key;
                Some(value)
            }
        }
    }

    /// The key of the last part, or `None` if the container is an array.
    fn key(&self) -> Option<&'a str> {
        match self {
            Open::Array { .. } => None,
            Open::Object { last, .. } => Some(last),
        }
    }

    /// Appends the step to the last part to a JSON Pointer.
    fn write_step(&self, path: &mut String) {
        match self {
            Open::Array { last, .. } => pointer::push_index(path, *last),
            Open::Object { last, .. } => pointer::push_key(path, last),
        }
    }
}

/// Goes through a value and everything in it.
#[derive(Clone)]
pub(super) struct PartWalk<'a> {
    /// The value to start with, until it's returned.
    start: Option<ValueRef<'a>>,
    /// The value returned last, whose parts come next.
    last: Option<ValueRef<'a>>,
    /// The containers around it, outermost first.
    open: Vec<Open<'a>>,
}

impl<'a> PartWalk<'a> {
    /// A walk through `value`.
    pub(super) fn new(value: ValueRef<'a>) -> PartWalk<'a> {
        PartWalk {
            start: Some(value),
            last: None,
            open: Vec::new(),
        }
    }

    /// Goes to the next value and returns it, or `None` at the end.
    pub(super) fn step(&mut self) -> Option<ValueRef<'a>> {
        if let Some(start) = self.start.take() {
            self.last = Some(start);
            return self.last;
        }
        self.open.extend(self.last.take().and_then(Open::of));
        while let Some(innermost) = self.open.last_mut() {
            self.last = innermost.advance();
            if self.last.is_some() {
                return self.last;
            }
            self.open.pop();
        }
        None
    }

    /// Returns the path from the value that the walk started with to the last one, as a JSON Pointer.
    pub(super) fn path(&self) -> String {
        let mut path = String::new();
        for open in &self.open {
            open.write_step(&mut path);
        }
        path
    }

    /// Returns the key of the last value, or `None` if it's an item of an array or the one that the walk started with.
    pub(super) fn key(&self) -> Option<&'a str> {
        self.open.last().and_then(Open::key)
    }

    /// Returns how many containers there are around the last value.
    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }
}
