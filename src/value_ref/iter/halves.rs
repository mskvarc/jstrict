//! Iterators over only the keys or only the values of an object.

use crate::value_ref::{Member, ObjectRefMembers, ValueRef};

/// Defines an iterator over the members of an object that returns one half of each: the key or the value.
macro_rules! half_iterator {
    ($(#[$doc:meta])* $name:ident gives $item:ty, by $half:path) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $name<'a> {
            /// The remaining members.
            members: ObjectRefMembers<'a>,
        }

        impl<'a> $name<'a> {
            /// The halves of `members`.
            pub(in crate::value_ref) const fn of(members: ObjectRefMembers<'a>) -> $name<'a> {
                $name { members }
            }
        }

        impl<'a> Iterator for $name<'a> {
            type Item = $item;

            #[inline]
            fn next(&mut self) -> Option<$item> {
                self.members.next().map($half)
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                self.members.size_hint()
            }
        }

        impl ExactSizeIterator for $name<'_> {}
    };
}

half_iterator! {
    /// The iterator of [`ObjectRef::keys`](crate::ObjectRef::keys): the keys, in order.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"x": 1, "y": 2}"#)?;
    /// if let Some(point) = doc.root().as_object() {
    ///     assert_eq!(point.keys().position(|key| key == "y"), Some(1));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ObjectRefKeys gives &'a str, by Member::key
}

half_iterator! {
    /// The iterator of [`ObjectRef::values`](crate::ObjectRef::values): the values, in order.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"a": true, "b": false}"#)?;
    /// if let Some(flags) = doc.root().as_object() {
    ///     assert!(!flags.values().all(|flag| flag.as_bool() == Some(true)));
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ObjectRefValues gives ValueRef<'a>, by Member::value
}
