//! What serde or a type of a program says about a value that doesn't fit.

use alloc::boxed::Box;

/// A message that came through serde, together with what of it may be shown to anybody.
#[derive(Clone, Debug)]
pub(crate) struct TypeMessage {
    /// The message.
    pub(super) text: Box<str>,
    /// The message without anything from the JSON.
    pub(super) redacted: RedactedMessage,
}

/// A message without anything from the JSON.
#[derive(Clone, Debug)]
pub(crate) enum RedactedMessage {
    /// The message as it is, because it has nothing from the JSON.
    Same,
    /// Another one that says the same.
    Other(Box<str>),
    /// Nothing, because a type wrote the message and only its author knows what is in it.
    Unknown,
}

impl TypeMessage {
    /// Creates a message.
    pub(crate) fn new(text: Box<str>, redacted: RedactedMessage) -> TypeMessage {
        TypeMessage { text, redacted }
    }
}

/// Two messages with the same text are equal, wherever they come from.
impl PartialEq for TypeMessage {
    fn eq(&self, other: &TypeMessage) -> bool {
        self.text == other.text
    }
}

impl Eq for TypeMessage {}
