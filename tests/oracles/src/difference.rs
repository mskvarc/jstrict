//! What a parser does otherwise than the reference, and why it may.
//!
//! Every parser is compared with the reference and never with another one, so a difference has one side that is right by
//! the text of the standard. A difference that no [`Departure`] of the parser explains is a fault of one of the two.

use std::ops::Range;

use crate::{
    event::{Event, Number, Reading, depth},
    layout::{self, INDENTED_DEPTH, Layout},
    parsers::{Keeps, Parser},
    reference::Fault,
};

/// One thing that a parser does otherwise.
#[derive(Clone, Debug, PartialEq)]
pub enum Difference {
    /// It accepts a text with this fault.
    Accepts(Fault),
    /// It refuses a JSON text.
    Refuses,
    /// It refuses a text for another reason, or at another place.
    Blames {
        /// The fault of the reference.
        expected: Fault,
        /// The fault of the parser.
        found: Fault,
    },
    /// It reads another value. These are the first events that disagree.
    Reads {
        /// The event of the reference, or `None` past the end of the value.
        expected: Option<Event>,
        /// The event of the parser.
        found: Option<Event>,
    },
    /// It gives a value or a key another place.
    Places {
        /// The bytes that the value or key takes, or `None` if there is no such value.
        expected: Option<Range<usize>>,
        /// The bytes that the parser tells.
        found: Option<Range<usize>>,
    },
    /// It promises to keep everything and tells no places.
    TellsNoPlaces,
    /// It writes the value in another way.
    Writes {
        /// The layout that was asked for.
        layout: Layout,
        /// The text of the reference.
        expected: String,
        /// The text of the parser.
        found: String,
    },
    /// It promises to keep everything and writes nothing in this layout.
    WritesNothing(Layout),
}

/// A known way in which a parser differs from the reference.
#[derive(Clone, Copy, Debug)]
pub struct Departure {
    /// What the parser does, and what the standard says about it.
    pub reason: &'static str,
    /// A text on which the parser does so and differs in nothing else.
    pub example: fn() -> String,
    /// The differences that it explains.
    pub explains: Explained,
}

/// The differences that a departure explains.
#[derive(Clone, Copy, Debug)]
pub enum Explained {
    /// An accepted text, chosen by the text and its fault.
    Accepts(fn(&[u8], Fault) -> bool),
    /// A refused text, chosen by the value in it.
    Refuses(fn(&[Event]) -> bool),
    /// Another value for a number, chosen by the text of the number.
    ReadsNumber(fn(&str) -> bool),
    /// The place of a value or a key, chosen by the text, the right place and the other one.
    Places(fn(&[u8], &Range<usize>, &Range<usize>) -> bool),
    /// Every text that is written in this layout.
    Writes(Layout),
}

impl Explained {
    /// Whether this is why a parser differs on `text`, where `expected` is the answer of the reference.
    #[must_use]
    pub fn covers(self, text: &[u8], expected: &Result<Reading, Fault>, difference: &Difference) -> bool {
        match self {
            Explained::Accepts(chosen) => matches!(difference, Difference::Accepts(fault) if chosen(text, *fault)),
            Explained::Refuses(chosen) => *difference == Difference::Refuses && expected.as_ref().is_ok_and(|reading| chosen(&reading.events)),
            Explained::ReadsNumber(chosen) => {
                matches!(difference, Difference::Reads { expected: Some(Event::Number(Number::Text(text))), found: Some(Event::Number(_)) } if chosen(text))
            }
            Explained::Places(chosen) => {
                matches!(difference, Difference::Places { expected: Some(expected), found: Some(found) } if chosen(text, expected, found))
            }
            Explained::Writes(chosen) => matches!(difference, Difference::Writes { layout, .. } if *layout == chosen),
        }
    }
}

impl Parser {
    /// Everything that this parser does otherwise on `text`, where `expected` is the answer of the reference.
    #[must_use]
    pub fn differences(&self, text: &[u8], expected: &Result<Reading, Fault>) -> Vec<Difference> {
        let (expected, found) = match (expected, (self.read)(text)) {
            (Err(fault), None) => {
                let found = (self.fault)(text).filter(|found| found != fault);
                return found.map(|found| Difference::Blames { expected: *fault, found }).into_iter().collect();
            }
            (Err(fault), Some(_)) => return vec![Difference::Accepts(*fault)],
            (Ok(_), None) => return vec![Difference::Refuses],
            (Ok(expected), Some(found)) => (expected, found),
        };
        let mut differences = Vec::new();
        differences.extend(self.other_event(&expected.events, &found.events));
        match (&expected.spans, &found.spans) {
            (Some(expected), Some(found)) => differences.extend(other_places(expected, found)),
            (_, None) if self.keeps == Keeps::Everything => differences.push(Difference::TellsNoPlaces),
            (_, None) | (None, Some(_)) => {}
        }
        for layout in [Layout::Compact, Layout::Indented] {
            if layout == Layout::Compact || depth(&expected.events) <= INDENTED_DEPTH {
                differences.extend(self.other_text(text, &expected.events, layout));
            }
        }
        differences
    }

    /// The differences on `text` that no departure of this parser explains.
    #[must_use]
    pub fn unexplained(&self, text: &[u8], expected: &Result<Reading, Fault>) -> Vec<Difference> {
        let explained = |difference: &Difference| self.departures.iter().any(|departure| departure.explains.covers(text, expected, difference));
        let mut differences = self.differences(text, expected);
        differences.retain(|difference| !explained(difference));
        differences
    }

    /// The first event that disagrees.
    fn other_event(&self, expected: &[Event], found: &[Event]) -> Option<Difference> {
        let agree = |(expected, found): &(&Event, &Event)| match self.keeps {
            Keeps::Value => found.agrees_with(expected),
            Keeps::Everything => found == expected,
        };
        let same = expected.iter().zip(found).take_while(agree).count();
        let (expected, found) = (expected.get(same).cloned(), found.get(same).cloned());
        (expected.is_some() || found.is_some()).then_some(Difference::Reads { expected, found })
    }

    /// The difference between the text that this parser writes and that of the reference, whose `events` have the text of
    /// each number.
    fn other_text(&self, text: &[u8], events: &[Event], layout: Layout) -> Option<Difference> {
        match (layout::write(events, layout), (self.write)(text, layout)) {
            (_, None) => (self.keeps == Keeps::Everything).then_some(Difference::WritesNothing(layout)),
            (expected, Some(found)) => (expected.as_ref() != Some(&found)).then(|| Difference::Writes {
                layout,
                expected: expected.unwrap_or_default(),
                found,
            }),
        }
    }
}

/// Every place that disagrees.
fn other_places(expected: &[Range<usize>], found: &[Range<usize>]) -> Vec<Difference> {
    (0..expected.len().max(found.len()))
        .map(|index| (expected.get(index).cloned(), found.get(index).cloned()))
        .filter(|(expected, found)| expected != found)
        .map(|(expected, found)| Difference::Places { expected, found })
        .collect()
}

#[cfg(test)]
mod tests;
