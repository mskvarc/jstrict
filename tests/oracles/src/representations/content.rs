//! What a value is, without what is in it.

use std::fmt::Debug;

use jstrict::{ArrayRef, Kind, Location, Number, NumberBuf, ObjectRef, ShapeError, ShapeErrorKind, Str, ValueRef, View};

/// The answers of the methods that read one value.
#[derive(Debug, PartialEq)]
pub(super) struct Content<'a> {
    /// Its kind.
    kind: Kind,
    /// Whether it is `null`.
    is_null: bool,
    /// Its boolean.
    bool: Option<bool>,
    /// The text of its number.
    number: Option<&'a str>,
    /// Its string.
    string: Option<&'a str>,
    /// How many items it has, and whether it has none.
    items: Option<(usize, bool)>,
    /// How many members it has, and whether it has none.
    members: Option<(usize, bool)>,
}

impl<'a> Content<'a> {
    /// What the methods of `value` say, which has to be what its view says.
    pub(super) fn of(value: ValueRef<'a>) -> Content<'a> {
        let content = Content {
            kind: value.kind(),
            is_null: value.is_null(),
            bool: value.as_bool(),
            number: value.as_number().map(Number::as_str),
            string: value.as_str(),
            items: value.as_array().map(|items| (items.len(), items.is_empty())),
            members: value.as_object().map(|members| (members.len(), members.is_empty())),
        };
        assert_eq!(content, Content::in_view(value.view()));
        content
    }

    /// What `view` says.
    fn in_view(view: View<'a>) -> Content<'a> {
        let nothing = Content {
            kind: Kind::Null,
            is_null: false,
            bool: None,
            number: None,
            string: None,
            items: None,
            members: None,
        };
        match view {
            View::Null => Content { is_null: true, ..nothing },
            View::Bool(bool) => Content {
                kind: Kind::Bool,
                bool: Some(bool),
                ..nothing
            },
            View::Number(number) => Content {
                kind: Kind::Number,
                number: Some(number.as_str()),
                ..nothing
            },
            View::String(string) => Content {
                kind: Kind::String,
                string: Some(string),
                ..nothing
            },
            View::Array(items) => Content {
                kind: Kind::Array,
                items: Some((items.len(), items.iter().next().is_none())),
                ..nothing
            },
            View::Object(members) => Content {
                kind: Kind::Object,
                members: Some((members.len(), members.iter().next().is_none())),
                ..nothing
            },
        }
    }
}

/// What an error says apart from its place.
fn complaint(error: &ShapeError) -> (ShapeErrorKind, Option<&str>, [Option<Kind>; 2], Option<&str>) {
    let number = error.number().map(Number::as_str);
    (error.kind(), error.key(), [error.expected(), error.found()], number)
}

/// Asserts that a node and its copy gave the same, or the same error, which has the place `place` for the node and none for
/// the copy.
pub(super) fn assert_same<T: PartialEq + Debug>(node: Result<T, ShapeError>, value: Result<T, ShapeError>, place: Option<Location>) {
    match (node, value) {
        (Err(node), Err(value)) => {
            assert_eq!(complaint(&node), complaint(&value));
            assert_eq!((node.location(), value.location()), (place, None));
        }
        (node, value) => assert_eq!(node, value),
    }
}

/// Asserts that a node and its copy turn into the same types of Rust.
pub(super) fn assert_same_conversions(node: ValueRef<'_>, value: ValueRef<'_>) {
    let place = node.location();
    macro_rules! assert_same_conversion {
        ($($target:ty, $content:expr;)*) => {
            $(assert_same(<$target>::try_from(node).map($content), <$target>::try_from(value).map($content), place);)*
        };
    }
    macro_rules! assert_same_number {
        ($($target:ident)*) => {
            $(assert_same($target::try_from(node), $target::try_from(value), place);)*
        };
    }
    assert_same_conversion! {
        bool, |bool| bool;
        &str, |string| string;
        String, |string| string;
        Str, |string| string.as_str().to_owned();
        &Number, Number::as_str;
        NumberBuf, |number| number.as_str().to_owned();
        f64, f64::to_bits;
        f32, f32::to_bits;
        ArrayRef<'_>, ArrayRef::len;
        ObjectRef<'_>, ObjectRef::len;
    }
    assert_same_number!(i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);
}
