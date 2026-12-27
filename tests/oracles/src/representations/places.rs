//! The places of the values and keys of a document, and the paths to them.

use std::ops::Range;

use jstrict::{Kind, Location, Member, Value, ValueRef};

use crate::{pointer::values_at, representations::content::Content};

/// The whitespace of RFC 8259 section 2.
const WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

/// How often the text of a document may be parsed again, for the arrays and objects in it. This is enough for all of them
/// in a text with as many levels, and keeps the time for a deeper one linear.
const LEVELS: usize = 32;

/// The length up to which every value of a text has its path followed. To find one takes as long as reading the text up to
/// the value.
const SHORT: usize = 1_000;

/// How many values of a longer text have their paths followed, at most.
const PATHS: usize = 32;

/// A place that goes through a text from its start to its end, and counts lines and characters on its way.
pub(super) struct Cursor<'a> {
    /// The text.
    text: &'a str,
    /// The bytes that are passed.
    offset: usize,
    /// The line, from 1.
    line: usize,
    /// The character in the line, from 1.
    column: usize,
    /// How many bytes of arrays and objects may still be parsed on their own.
    budget: usize,
    /// The offset from which on the next value has its path followed.
    next_path: usize,
}

impl<'a> Cursor<'a> {
    /// The start of `text`.
    pub(super) fn new(text: &'a str) -> Cursor<'a> {
        Cursor {
            text,
            offset: 0,
            line: 1,
            column: 1,
            budget: LEVELS * text.len(),
            next_path: 0,
        }
    }

    /// Asserts that `member` starts with the text of its key and ends with its value, and that nothing but a colon is
    /// between them.
    pub(super) fn assert_key(&mut self, member: Member<'_>) {
        let (all, key, value) = (member.span().unwrap(), member.key_span().unwrap(), member.value().span().unwrap());
        assert_eq!(all.range(), key.start()..value.end());
        assert_eq!(self.cut(key.end()..value.start()).trim_matches(WHITESPACE), ":");
        assert_eq!(Value::parse(self.cut(key.range())).unwrap().as_str(), Some(member.key()));
        let place = member.key_location().unwrap();
        assert_eq!(place.span(), key);
        self.assert_reaches(place);
    }

    /// Asserts that the text of `value` is one that means the same on its own, without whitespace around it.
    pub(super) fn assert_value(&mut self, value: ValueRef<'_>) {
        let span = value.span().unwrap();
        let text = self.cut(span.range());
        assert_eq!(value.source(), Some(text));
        assert_eq!(text.trim_matches(WHITESPACE), text);
        if self.may_parse(value.kind(), text) {
            assert_holds_the_same(value, ValueRef::from(&Value::parse(text).unwrap()));
        }
        let place = value.location().unwrap();
        assert_eq!(place.span(), span);
        self.assert_reaches(place);
    }

    /// Asserts that the place of `value` has the path that a walk gives the value, that the keys of its members have those of
    /// their values, and that the path leads from `root` to the value.
    pub(super) fn assert_path(&mut self, root: ValueRef<'_>, value: ValueRef<'_>, of_walk: impl FnOnce() -> String) {
        if self.offset < self.next_path {
            return;
        }
        self.next_path = if self.text.len() <= SHORT { 0 } else { self.offset + self.text.len() / PATHS };
        let path = value.location().unwrap().path_in(self.text);
        assert_eq!(path, of_walk());
        assert!(
            values_at(root, &path).iter().any(|found| found.span() == value.span()),
            "{path:?} does not lead to the value at {}",
            self.offset
        );
        // One key is enough for a long text, in which an object can have any number of them.
        let keys = if self.next_path == 0 { usize::MAX } else { 1 };
        for member in value.as_object().iter().flat_map(|object| object.members()).take(keys) {
            let of_value = member.value().location().unwrap().path_in(self.text);
            assert_eq!(member.key_location().unwrap().path_in(self.text), of_value);
        }
    }

    /// Whether `text`, which is that of a value of this kind, is to be parsed. This is what the budget is spent on.
    fn may_parse(&mut self, kind: Kind, text: &str) -> bool {
        match kind {
            Kind::Null | Kind::Bool | Kind::Number | Kind::String => true,
            Kind::Array | Kind::Object => {
                let left = self.budget.checked_sub(text.len());
                self.budget = left.unwrap_or(self.budget);
                left.is_some()
            }
        }
    }

    /// The text at `range`.
    fn cut(&self, range: Range<usize>) -> &'a str {
        self.text.get(range).unwrap()
    }

    /// Goes on to the start of `place`, and asserts that its line and its column are the ones there.
    fn assert_reaches(&mut self, place: Location) {
        let start = place.span().start();
        for character in self.cut(self.offset..start).chars() {
            if character == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.offset = start;
        assert_eq!((place.line(), place.column()), (self.line, self.column), "at {start}");
    }
}

/// Asserts that two values are the same, down to the text of each number and the order of the members.
fn assert_holds_the_same(left: ValueRef<'_>, right: ValueRef<'_>) {
    let mut open = vec![(left, right)];
    while let Some((left, right)) = open.pop() {
        assert_eq!(Content::of(left), Content::of(right));
        if let (Some(left), Some(right)) = (left.as_array(), right.as_array()) {
            open.extend(left.iter().zip(right));
        }
        if let (Some(left), Some(right)) = (left.as_object(), right.as_object()) {
            assert!(left.iter().map(|(key, _)| key).eq(right.iter().map(|(key, _)| key)));
            open.extend(left.iter().map(|(_, value)| value).zip(right.iter().map(|(_, value)| value)));
        }
    }
}
