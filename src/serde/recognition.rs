//! How the crate's types find out what they are talking to.
//!
//! A number only keeps its text when both sides are jstrict, and serde has no way to say who is on the other side. The
//! one thing it lets a type ask is whether a format is human readable. The serializers and deserializers of this crate
//! say no to every eighth question and yes to the others, while any other format gives the same answer every time. So
//! the crate's types ask eight times. No key or string in a document plays a part in this, so data can't pass for a
//! number.
//!
//! serde's buffers need something else. `#[serde(flatten)]`, untagged enums and a few others read from a buffer or
//! write into one, and a buffer says that it's human readable no matter who is on its other side. But its errors have
//! the error type of the format. serde can make such an error out of any message, and there is one message that the
//! error of this crate answers.
//!
//! A type that asks once or twice is told that JSON is human readable, which is true. It can also ask before it passes
//! the serializer on to one of the crate's types, because any eight questions in a row get exactly one no, wherever
//! they start.

use crate::error::Error;
use alloc::string::{String, ToString};
use core::{
    any,
    cell::Cell,
    fmt,
    sync::atomic::{AtomicU8, Ordering},
};

/// One in this many questions is answered with no.
const ROUND: u8 = 8;

/// Counts the questions that a serializer or deserializer of the crate has been asked.
///
/// The counter is atomic so that both can be shared between threads, like every type of the crate. Two threads never
/// add to it at the same time, because each question is about the value that is written or read next.
#[derive(Debug, Default)]
pub(super) struct Questions {
    /// How many there were. Starts again at 0 after 255.
    asked: AtomicU8,
}

impl Questions {
    /// Answers the next question, whether JSON is human readable.
    pub(super) fn answer(&self) -> bool {
        // This is a separate load and store because some targets have no compare-and-swap.
        let asked = self.asked.load(Ordering::Relaxed).wrapping_add(1);
        self.asked.store(asked, Ordering::Relaxed);
        answer_to(asked)
    }
}

/// Counts the questions of a serializer that nobody outside the crate can name.
///
/// Such a serializer is never shared between threads, so this doesn't need an atomic. That lets the compiler work out
/// all eight answers ahead of time, and asking adds no work when a number is written.
#[derive(Debug, Default)]
pub(super) struct OwnQuestions {
    /// How many there were. Starts again at 0 after 255.
    asked: Cell<u8>,
}

impl OwnQuestions {
    /// Answers the next question, whether JSON is human readable.
    #[inline]
    pub(super) fn answer(&self) -> bool {
        let asked = self.asked.get().wrapping_add(1);
        self.asked.set(asked);
        answer_to(asked)
    }
}

/// Returns the answer to a question by its number.
#[inline]
fn answer_to(question: u8) -> bool {
    !question.is_multiple_of(ROUND)
}

/// What one of the crate's types is written to or read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Peer {
    /// A serializer or deserializer of the crate, or a wrapper that passes the question on to it.
    Jstrict,
    /// Another format whose documents are text.
    Text,
    /// Another format whose documents are bytes.
    Binary,
}

impl Peer {
    /// Returns the kind of format that answers with `is_human_readable`.
    #[inline]
    pub(super) fn of(is_human_readable: impl Fn() -> bool) -> Peer {
        match (0..ROUND).filter(|_| is_human_readable()).count() {
            0 => Peer::Binary,
            yes if yes + 1 == usize::from(ROUND) => Peer::Jstrict,
            _ => Peer::Text,
        }
    }
}

/// The message that the error of the crate answers.
const WHOSE_ERROR: &str = "jstrict asks whose error this is";

/// The answer. No other error gives it.
const OWN_ERROR: &str = "this is an error of jstrict";

/// Returns the text for an error of the crate with this `message`.
pub(super) fn text_of_error(message: String) -> String {
    if message == WHOSE_ERROR { OWN_ERROR.into() } else { message }
}

/// Whether the errors that `custom` makes out of a message are errors of this crate, which means that jstrict is on the
/// other side.
///
/// serde has one error trait for serializers and another one for deserializers, so each caller passes the function of
/// its own trait. A type can have another format read something while jstrict is reading the type. What it reads that
/// way comes with the errors of the other format, so it's never mistaken for something from jstrict.
pub(super) fn is_own_error<E: fmt::Display>(custom: impl FnOnce(&'static str) -> E) -> bool {
    // Different types can have the same name, so a match proves nothing yet. A different name rules the type out
    // cheaply.
    any::type_name::<E>() == any::type_name::<Error>() && custom(WHOSE_ERROR).to_string() == OWN_ERROR
}

#[cfg(test)]
mod tests {
    use crate::{
        error::Error,
        serde::recognition::{OwnQuestions, Peer, Questions, is_own_error},
    };
    use serde_core::{
        de::{self, value},
        ser,
    };

    #[test]
    fn a_format_of_the_crate_is_known_after_any_number_of_questions() {
        for before in 0..300 {
            let questions = Questions::default();
            for _ in 0..before {
                questions.answer();
            }
            assert_eq!(Peer::of(|| questions.answer()), Peer::Jstrict, "{before}");
            let questions = OwnQuestions::default();
            for _ in 0..before {
                questions.answer();
            }
            assert_eq!(Peer::of(|| questions.answer()), Peer::Jstrict, "{before}");
        }
    }

    #[test]
    fn a_type_that_asks_up_to_seven_times_hears_that_json_is_readable() {
        let questions = Questions::default();
        assert!((0..7).all(|_| questions.answer()));
    }

    #[test]
    fn only_the_error_of_the_crate_is_known_as_its_own() {
        assert!(is_own_error::<Error>(de::Error::custom) && is_own_error::<Error>(ser::Error::custom));
        assert!(!is_own_error::<value::Error>(de::Error::custom));
        assert!(!is_own_error::<serde_json::Error>(ser::Error::custom));
    }

    #[test]
    fn any_other_format_is_what_it_says() {
        assert_eq!(Peer::of(|| true), Peer::Text);
        assert_eq!(Peer::of(|| false), Peer::Binary);
    }
}
