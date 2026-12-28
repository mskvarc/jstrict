//! A [`ValueRef`](crate::ValueRef) in two words.
//!
//! What a [`ValueRef`](crate::ValueRef) points to is one of four things, and an enum of them is passed to a function
//! through memory, although it's no larger than a `&str`. A program that goes through a value calls a function for each
//! part of it, so this form is what it hands over: a pointer and a number, which take two registers.
//!
//! The number says what the pointer points to. That it's right is what the memory safety of this file depends on, and
//! nothing outside of it can make one.

use crate::{
    document::{Document, NodeRef},
    value::{Array, Object, Value},
    value_ref::Target,
};
use core::{marker::PhantomData, ptr::NonNull};

/// The number for a value. The numbers of the nodes of a document are all below it, because they're `u32`.
const VALUE: u64 = 1 << 32;

/// The number for an array.
const ARRAY: u64 = 2 << 32;

/// The number for an object.
const OBJECT: u64 = 3 << 32;

/// A [`Target`] as a pointer and a number.
#[derive(Clone, Copy)]
pub(super) struct Packed<'a> {
    /// The value, the array, the object, or the document that the node is in.
    pointer: NonNull<()>,
    /// The number of the node, or which of the others it is.
    number: u64,
    /// What it borrows.
    target: PhantomData<Target<'a>>,
}

#[expect(unsafe_code, reason = "a pointer without a type is not `Send`")]
// SAFETY: it's one of the references in a `Target`, and `packed_is_shared_like_a_target` checks that those are `Send`.
unsafe impl Send for Packed<'_> {}
#[expect(unsafe_code, reason = "a pointer without a type is not `Sync`")]
// SAFETY: like `Send`.
unsafe impl Sync for Packed<'_> {}

impl<'a> Packed<'a> {
    /// Packs a reference.
    #[inline]
    pub(super) fn new(target: Target<'a>) -> Packed<'a> {
        let (pointer, number) = match target {
            Target::Value(value) => (NonNull::from(value).cast(), VALUE),
            Target::Array(array) => (NonNull::from(array).cast(), ARRAY),
            Target::Object(object) => (NonNull::from(object).cast(), OBJECT),
            Target::Node(node) => (NonNull::from(node.document()).cast(), u64::from(node.number())),
        };
        Packed {
            pointer,
            number,
            target: PhantomData,
        }
    }

    /// Returns the reference.
    #[expect(unsafe_code, reason = "a pointer has one of four types, which only the number beside it knows")]
    #[inline]
    pub(super) fn target(self) -> Target<'a> {
        match (u32::try_from(self.number), self.number) {
            // SAFETY: `new` has made the pointer from a `&'a Document` if it has given it a number below `VALUE`.
            (Ok(number), _) => Target::Node(NodeRef::new(unsafe { self.pointer.cast::<Document>().as_ref() }, number)),
            // SAFETY: `new` has made the pointer from a `&'a Value` if it has given it this number.
            (Err(_), VALUE) => Target::Value(unsafe { self.pointer.cast::<Value>().as_ref() }),
            // SAFETY: `new` has made the pointer from a `&'a Array` if it has given it this number.
            (Err(_), ARRAY) => Target::Array(unsafe { self.pointer.cast::<Array>().as_ref() }),
            // SAFETY: `new` has made the pointer from a `&'a Object` in every other case.
            (Err(_), _) => Target::Object(unsafe { self.pointer.cast::<Object>().as_ref() }),
        }
    }
}

/// Compiles only as long as what's packed can go to another thread and be read there.
const fn packed_is_shared_like_a_target<T: Send + Sync>() {}
const _: () = packed_is_shared_like_a_target::<Target<'static>>();

#[cfg(test)]
mod tests {
    use crate::{
        document::{Document, NodeRef},
        value::{Array, Object, Value},
        value_ref::{Target, packed::Packed},
    };
    use core::{mem::size_of, ptr};

    #[test]
    fn a_reference_comes_out_as_it_went_in() {
        let (value, array, object) = (Value::from(1), Array::from([1]), Object::from([("a", 1)]));
        let document = Document::parse("[1]").unwrap();
        assert!(matches!(Packed::new(Target::Value(&value)).target(), Target::Value(same) if ptr::from_ref(same) == &raw const value && *same == 1));
        assert!(matches!(Packed::new(Target::Array(&array)).target(), Target::Array(same) if ptr::from_ref(same) == &raw const array && same.len() == 1));
        assert!(matches!(Packed::new(Target::Object(&object)).target(), Target::Object(same) if ptr::from_ref(same) == &raw const object && same.len() == 1));
        for number in [0, 1, u32::MAX] {
            let Target::Node(node) = Packed::new(Target::Node(NodeRef::new(&document, number))).target() else {
                panic!("node {number} is something else");
            };
            assert!(ptr::from_ref(node.document()) == &raw const document && node.document().source() == "[1]");
            assert_eq!(node.number(), number);
        }
    }

    #[test]
    fn it_is_a_pointer_and_a_number() {
        assert_eq!(size_of::<Packed<'_>>(), size_of::<(usize, u64)>());
        assert_eq!(size_of::<Option<Packed<'_>>>(), size_of::<(usize, u64)>());
    }
}
