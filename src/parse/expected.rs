//! What the grammar allows at the point where a text breaks it.

use core::fmt;

/// What could be where a text has a wrong character or its end. The message of the error says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Expected {
    /// The value of the whole text.
    Value,
    /// The first item of an array, or its end.
    FirstItem,
    /// The item after a comma.
    Item,
    /// What follows an item.
    NextItem,
    /// The first key of an object, or its end.
    FirstKey,
    /// The key after a comma.
    Key,
    /// What follows a key.
    Colon,
    /// The value of a member.
    MemberValue,
    /// What follows a member.
    NextMember,
    /// Nothing more.
    End,
    /// The rest of `null`.
    Null,
    /// The rest of `true`.
    True,
    /// The rest of `false`.
    False,
    /// A digit that a number needs.
    Digit,
    /// Anything but a digit, because a number that starts with a zero can't have another digit before its point.
    LoneZero,
    /// A character of a string, or its end.
    StringCharacter,
    /// The rest of an escape.
    Escape,
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Expected::Value => "a value",
            Expected::FirstItem => "a value or ']'",
            Expected::Item => "a value after ','",
            Expected::NextItem => "',' or ']'",
            Expected::FirstKey => "a key in double quotes or '}'",
            Expected::Key => "a key in double quotes after ','",
            Expected::Colon => "':' after the key",
            Expected::MemberValue => "a value after ':'",
            Expected::NextMember => "',' or '}'",
            Expected::End => "the end of the text",
            Expected::Null => "null",
            Expected::True => "true",
            Expected::False => "false",
            Expected::Digit => "a digit",
            Expected::LoneZero => "no digit after a leading zero",
            Expected::StringCharacter => "'\"' at the end of the string",
            Expected::Escape => "the rest of an escape",
        })
    }
}
