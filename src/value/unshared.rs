//! Moves a value out of the block that it was built in.
//!
//! Some targets have no instruction that changes a number in memory in one step. On them a block can't count its owners,
//! because one thread could miss an owner that another one adds or takes away. So there no value keeps a block. It's only
//! the place where a value is built, and after that each array, object and long text gets an allocation of its own, which
//! is the form that a changed one has on every target.

use crate::{
    memory::{self, NoMemory},
    value::{Member, Str, Value},
};
use alloc::vec::Vec;
use core::{
    mem::{self, ManuallyDrop},
    slice,
};

/// The remaining parts of a container, which are still those of the block.
enum Open<'v> {
    /// The items of an array.
    Items(slice::IterMut<'v, Value>),
    /// The members of an object.
    Members(slice::IterMut<'v, Member>),
}

impl<'v> Open<'v> {
    /// Returns the parts of `value`, or `None` if it isn't a container.
    fn of(value: &'v mut Value) -> Option<Open<'v>> {
        match value {
            Value::Array(array) => Some(Open::Items(array.iter_mut())),
            Value::Object(object) => Some(Open::Members(object.members_mut())),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
        }
    }

    /// Returns the next value, with its key if it's in an object.
    fn next(&mut self) -> Option<(Option<&'v mut Str>, &'v mut Value)> {
        match self {
            Open::Items(items) => items.next().map(|item| (None, item)),
            Open::Members(members) => members.next().map(Member::parts_mut).map(|(key, value)| (Some(key), value)),
        }
    }
}

/// Gives everything in `value` an allocation of its own. If there's no memory for that, everything is given back.
///
/// This goes through the containers in a loop, from the outside to the inside. It keeps a list of the ones that it's in.
///
/// # Safety
///
/// Every list and every long text in `value` lies in a block and isn't an owner of it, `value` itself included. The block
/// is there until this returns.
#[expect(unsafe_code, reason = "parts change from the block to allocations of their own")]
pub(super) unsafe fn moved_out(value: Value) -> Result<Value, NoMemory> {
    let mut value = ManuallyDrop::new(value);
    // There has to be room for the parts of a value before it leaves the block, because they have to follow.
    let mut open: Vec<Open<'_>> = memory::list(1)?;
    // SAFETY: the parts of the value follow in the loop below. If this fails, the value goes without a drop.
    unsafe { leave_block(&mut value) }?;
    let mut value = ManuallyDrop::into_inner(value);
    let mut answer = Ok(());
    let mut inner = Open::of(&mut value);
    loop {
        if let Some(parts) = inner.take() {
            open.push(parts);
        }
        let Some(parts) = open.last_mut() else { break };
        let Some((key, value)) = parts.next() else {
            open.pop();
            continue;
        };
        answer = answer.and_then(|()| open.try_reserve(1).map_err(NoMemory::from));
        if let Some(key) = key {
            answer = answer.and_then(|()| key.leave_block());
            if answer.is_err() {
                // It's still in the block, or was never moved out of it, and owns nothing.
                mem::forget(mem::take(key));
            }
        }
        // SAFETY: the parts of the value come next.
        answer = answer.and_then(|()| unsafe { leave_block(value) });
        if answer.is_err() {
            mem::forget(mem::take(value));
        }
        inner = Open::of(value);
    }
    answer.map(|()| value)
}

/// Gives a value an allocation of its own, if it needs one. Its parts stay those of the block.
///
/// # Safety
///
/// As for `List::leave_block`.
#[expect(unsafe_code, reason = "the parts of a list change from the block to an allocation of their own")]
unsafe fn leave_block(value: &mut Value) -> Result<(), NoMemory> {
    match value {
        Value::Null | Value::Bool(_) => Ok(()),
        Value::Number(number) => number.leave_block(),
        Value::String(string) => string.leave_block(),
        // SAFETY: as the caller promises.
        Value::Array(array) => unsafe { array.leave_block() },
        // SAFETY: as the caller promises.
        Value::Object(object) => unsafe { object.leave_block() },
    }
}
