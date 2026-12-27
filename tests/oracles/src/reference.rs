//! The grammar of RFC 8259, one function for each rule, which decides what the other parsers have to answer.
//!
//! It is slow and recursive on purpose, so that each function can be read beside the rule it follows. Where the
//! standard leaves a choice, the reference takes the strict one: a text with a byte order mark is refused (section 8.1),
//! and so is an escape that names half of a surrogate pair (section 8.2), because no text in UTF-8 can hold it.
//!
//! It also knows where in the value a text stops being JSON, by the rule of `Location::path_in`.

use std::{collections::HashMap, mem, ops::Range, str::from_utf8};

use crate::event::{Event, Number, Reading};

/// The stack that is left when a level of nesting gets a new piece.
const RED_ZONE: usize = 128 * 1024;

/// The size of a new piece of stack.
const STACK: usize = 4 * 1024 * 1024;

/// Why a text is no JSON text, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// What is wrong.
    pub kind: FaultKind,
    /// The byte offset at which the fault starts. For an escape it is the offset of its reverse solidus, and for a text
    /// that ends too early the length of the text.
    pub offset: usize,
}

/// What is wrong with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// The text ends where the grammar wants more.
    UnexpectedEnd,
    /// The character is none that the grammar allows there.
    Unexpected,
    /// The bytes are not UTF-8, which section 8.1 requires.
    InvalidUtf8,
    /// The reverse solidus starts no escape of section 7.
    InvalidEscape,
    /// The escape names one half of a surrogate pair, and the escape of the other half does not stand beside it.
    LoneSurrogate,
    /// The key is that of an earlier member of the same object, where [`Limits::unique_keys`] is set.
    DuplicateKey {
        /// The offset of the first member with it.
        first: Option<usize>,
    },
    /// The bracket opens more levels than [`Limits::levels`].
    DepthLimit,
    /// The character starts one more value than [`Limits::values`].
    ValueLimit,
}

/// What is refused besides what the grammar refuses. RFC 8259 section 9 allows limits on the size of a text and on nesting,
/// and section 4 calls for unique keys.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    /// The most arrays and objects that may be open at once, or any number.
    pub levels: Option<usize>,
    /// The most values that the text may have, or any number.
    pub values: Option<usize>,
    /// Whether the keys of an object have to differ.
    pub unique_keys: bool,
}

/// Reads a JSON text, or finds the fault that ends it.
///
/// The text is read from left to right. The first character after which no JSON text can follow decides the kind of the
/// fault, and the offset is where that fault starts. An escape counts as one step, so its four digits are all read
/// before the half of a surrogate pair that they name is judged. Any fault in the escape of the second half belongs to
/// the pair, which is then a lone surrogate at its first half.
///
/// A byte that is not UTF-8 is a fault where it stands, also in the middle of an escape. Bytes are judged one character
/// at a time, so a character that the end of the text cuts off is not UTF-8 either, and no unexpected end.
///
/// # Errors
///
/// That fault.
pub fn read(text: &[u8]) -> Result<Reading, Fault> {
    read_within(text, Limits::default())
}

/// Reads a JSON text within limits, or finds the first fault, as [`read`] does.
///
/// A bracket is a fault where it opens a level too many, and a duplicate key is one from its first quote on. The value that is
/// one too many is a fault at its first character, whatever comes behind that.
///
/// # Errors
///
/// That fault.
pub fn read_within(text: &[u8], limits: Limits) -> Result<Reading, Fault> {
    read_with_the_way(text, limits).map_err(|(fault, _)| fault)
}

/// The JSON Pointer (RFC 6901) to the innermost value or member that the first fault of a text is in, or `None` if the text
/// has no fault.
///
/// A member starts when its key is complete. An item starts with the comma in front of it, and the first one with anything
/// but the bracket that ends the array. What stands directly behind a number or a literal name belongs to it, up to a
/// quotation mark, a comma, a colon, a bracket or whitespace. Everything else is in the value around it.
#[must_use]
pub fn path_of_fault(text: &[u8], limits: Limits) -> Option<String> {
    let (_, way) = read_with_the_way(text, limits).err()?;
    Some(way.iter().map(Step::pointer).collect())
}

/// Like [`read_within`], and a fault comes with the way to where it is.
fn read_with_the_way(text: &[u8], limits: Limits) -> Result<Reading, (Fault, Vec<Step>)> {
    let end = from_utf8(text).map_or_else(|error| error.valid_up_to(), str::len);
    let valid = text.get(..end).and_then(|valid| from_utf8(valid).ok()).unwrap_or_default();
    let mut reader = Reader::new(valid, limits);
    reader.goes_on = end < text.len();
    let fault = match reader.json_text() {
        Err(fault) if !reader.goes_on || fault.kind != FaultKind::UnexpectedEnd => fault,
        Ok(reading) if !reader.goes_on => return Ok(reading),
        Ok(_) | Err(_) => Fault {
            kind: FaultKind::InvalidUtf8,
            offset: end,
        },
    };
    Err((fault, reader.way))
}

/// A step from an array or an object to a part of it.
enum Step {
    /// To the item with this number, from 0.
    Item(usize),
    /// To the member with this key.
    Member(String),
}

impl Step {
    /// The step as RFC 6901 section 3 writes it.
    fn pointer(&self) -> String {
        match self {
            Step::Item(number) => format!("/{number}"),
            Step::Member(key) => format!("/{}", key.replace('~', "~0").replace('/', "~1")),
        }
    }
}

/// The place in a text up to which it follows the grammar, and what was read on the way.
struct Reader<'a> {
    /// The whole text.
    text: &'a str,
    /// The offset of the next character.
    at: usize,
    /// The events so far.
    events: Vec<Event>,
    /// The bytes of each value and key so far. One that is still being read ends where it starts.
    spans: Vec<Range<usize>>,
    /// The limits.
    limits: Limits,
    /// The arrays and objects that are open.
    open: usize,
    /// The values that have started.
    values: usize,
    /// The way to the value or member that is being read.
    way: Vec<Step>,
    /// Whether bytes that are not UTF-8 stand behind the text.
    goes_on: bool,
}

impl<'a> Reader<'a> {
    /// A reader at the start of `text`.
    fn new(text: &'a str, limits: Limits) -> Reader<'a> {
        Reader {
            text,
            at: 0,
            events: Vec::new(),
            spans: Vec::new(),
            limits,
            open: 0,
            values: 0,
            way: Vec::new(),
            goes_on: false,
        }
    }

    /// Section 2: `JSON-text = ws value ws`.
    fn json_text(&mut self) -> Result<Reading, Fault> {
        self.whitespace();
        self.value()?;
        self.whitespace();
        match self.peek() {
            None => Ok(Reading {
                events: mem::take(&mut self.events),
                spans: Some(mem::take(&mut self.spans)),
            }),
            Some(_) => Err(self.unexpected()),
        }
    }

    /// Section 2: `ws`, any number of spaces, tabs, line feeds and carriage returns.
    fn whitespace(&mut self) {
        while self.accept(|c| matches!(c, ' ' | '\t' | '\n' | '\r')).is_some() {}
    }

    /// Section 3: `value = false / null / true / object / array / number / string`.
    fn value(&mut self) -> Result<(), Fault> {
        self.count_value()?;
        let span = self.open_span();
        match self.peek() {
            Some('f') => self.literal("false", Event::Bool(false))?,
            Some('n') => self.literal("null", Event::Null)?,
            Some('t') => self.literal("true", Event::Bool(true))?,
            Some('{') => stacker::maybe_grow(RED_ZONE, STACK, || self.object())?,
            Some('[') => stacker::maybe_grow(RED_ZONE, STACK, || self.array())?,
            Some('-' | '0'..='9') => self.number()?,
            Some('"') => {
                let string = self.string()?;
                self.events.push(Event::String(string));
            }
            Some(_) | None => return Err(self.unexpected()),
        }
        self.close_span(span);
        if matches!(self.events.last(), Some(Event::Null | Event::Bool(_) | Event::Number(_))) {
            self.end_word()?;
        }
        Ok(())
    }

    /// The end of a number or a literal name. No grammar allows another character here than the ones that end it, so this
    /// only finds the fault while the way still leads to the value.
    fn end_word(&self) -> Result<(), Fault> {
        let ends = |next| matches!(next, '"' | ',' | ':' | '[' | ']' | '{' | '}' | ' ' | '\t' | '\n' | '\r');
        if self.peek().map_or(self.goes_on, |next| !ends(next)) {
            return Err(self.unexpected());
        }
        Ok(())
    }

    /// Counts the value that starts here, if the character is one that can start a value.
    fn count_value(&mut self) -> Result<(), Fault> {
        if !matches!(self.peek(), Some('f' | 'n' | 't' | '{' | '[' | '-' | '0'..='9' | '"')) {
            return Ok(());
        }
        self.values += 1;
        if self.limits.values.is_some_and(|values| self.values > values) {
            return Err(Fault {
                kind: FaultKind::ValueLimit,
                offset: self.at,
            });
        }
        Ok(())
    }

    /// Section 3: a literal name, in lower case.
    fn literal(&mut self, name: &str, event: Event) -> Result<(), Fault> {
        for expected in name.chars() {
            self.expect(|c| c == expected)?;
        }
        self.events.push(event);
        Ok(())
    }

    /// Section 4: `object = begin-object [ member *( value-separator member ) ] end-object`.
    fn object(&mut self) -> Result<(), Fault> {
        self.open('{')?;
        self.events.push(Event::StartObject);
        let mut keys = HashMap::new();
        self.whitespace();
        if self.peek() != Some('}') {
            self.member(&mut keys)?;
            while self.accept(|c| c == ',').is_some() {
                self.whitespace();
                self.member(&mut keys)?;
            }
        }
        self.expect(|c| c == '}')?;
        self.open -= 1;
        self.events.push(Event::EndObject);
        Ok(())
    }

    /// The bracket that starts an array or an object.
    fn open(&mut self, bracket: char) -> Result<(), Fault> {
        let offset = self.at;
        self.expect(|c| c == bracket)?;
        self.open += 1;
        if self.limits.levels.is_some_and(|levels| self.open > levels) {
            let kind = FaultKind::DepthLimit;
            return Err(Fault { kind, offset });
        }
        Ok(())
    }

    /// Section 4: `member = string name-separator value`, and the whitespace behind it. `keys` has the keys of the earlier
    /// members and their offsets.
    fn member(&mut self, keys: &mut HashMap<String, usize>) -> Result<(), Fault> {
        let offset = self.at;
        let span = self.open_span();
        let key = self.string()?;
        self.close_span(span);
        self.way.push(Step::Member(key.clone()));
        if self.limits.unique_keys {
            let first = keys.insert(key.clone(), offset);
            if first.is_some() {
                let kind = FaultKind::DuplicateKey { first };
                return Err(Fault { kind, offset });
            }
        }
        self.events.push(Event::Key(key));
        self.whitespace();
        self.expect(|c| c == ':')?;
        self.whitespace();
        self.value()?;
        self.way.pop();
        self.whitespace();
        Ok(())
    }

    /// Section 5: `array = begin-array [ value *( value-separator value ) ] end-array`.
    fn array(&mut self) -> Result<(), Fault> {
        self.open('[')?;
        self.events.push(Event::StartArray);
        self.whitespace();
        if self.peek() != Some(']') {
            // A text that ends here has no item yet.
            if self.peek().is_some() || self.goes_on {
                self.item(0)?;
            }
            for number in 1.. {
                if self.accept(|c| c == ',').is_none() {
                    break;
                }
                self.item(number)?;
            }
        }
        self.expect(|c| c == ']')?;
        self.open -= 1;
        self.events.push(Event::EndArray);
        Ok(())
    }

    /// The item of an array with this number, and the whitespace around it.
    fn item(&mut self, number: usize) -> Result<(), Fault> {
        self.way.push(Step::Item(number));
        self.whitespace();
        self.value()?;
        self.way.pop();
        self.whitespace();
        Ok(())
    }

    /// Section 6: `number = [ minus ] int [ frac ] [ exp ]`, where `int` is a zero alone or starts with another digit.
    fn number(&mut self) -> Result<(), Fault> {
        let start = self.at;
        self.accept(|c| c == '-');
        if self.accept(|c| c == '0').is_none() {
            self.digits()?;
        }
        if self.accept(|c| c == '.').is_some() {
            self.digits()?;
        }
        if self.accept(|c| matches!(c, 'e' | 'E')).is_some() {
            self.accept(|c| matches!(c, '+' | '-'));
            self.digits()?;
        }
        let text = self.text.get(start..self.at).unwrap_or_default();
        self.events.push(Event::Number(Number::Text(text.to_owned())));
        Ok(())
    }

    /// Section 6: `1*DIGIT`.
    fn digits(&mut self) -> Result<(), Fault> {
        self.expect(|c| c.is_ascii_digit())?;
        while self.accept(|c| c.is_ascii_digit()).is_some() {}
        Ok(())
    }

    /// Section 7: `string = quotation-mark *char quotation-mark`.
    fn string(&mut self) -> Result<String, Fault> {
        self.expect(|c| c == '"')?;
        let mut string = String::new();
        loop {
            match self.peek() {
                Some('"') => break,
                Some('\\') => string.push(self.escape()?),
                Some(_) | None => string.push(self.expect(|c| c >= ' ')?),
            }
        }
        self.expect(|c| c == '"')?;
        Ok(string)
    }

    /// Section 7: an escape. One that names a code unit above the Basic Multilingual Plane takes two of them.
    fn escape(&mut self) -> Result<char, Fault> {
        let start = self.at;
        let invalid = Fault {
            kind: FaultKind::InvalidEscape,
            offset: start,
        };
        let lone = Fault {
            kind: FaultKind::LoneSurrogate,
            offset: start,
        };
        self.expect(|c| c == '\\')?;
        let simple = match self.expect_or(|_| true, invalid)? {
            'u' => None,
            '"' => Some('"'),
            '\\' => Some('\\'),
            '/' => Some('/'),
            'b' => Some('\u{8}'),
            'f' => Some('\u{c}'),
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            _ => return Err(invalid),
        };
        if let Some(character) = simple {
            return Ok(character);
        }
        let unit = self.code_unit(invalid)?;
        if !(0xd800..0xdc00).contains(&unit) {
            return char::from_u32(unit).ok_or(lone);
        }
        self.expect_or(|c| c == '\\', lone)?;
        self.expect_or(|c| c == 'u', lone)?;
        let low = self.code_unit(lone)?;
        if !(0xdc00..0xe000).contains(&low) {
            return Err(lone);
        }
        char::from_u32(0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00)).ok_or(lone)
    }

    /// Section 7: `4HEXDIG`. Another character is the fault `otherwise`.
    fn code_unit(&mut self, otherwise: Fault) -> Result<u32, Fault> {
        let mut unit = 0;
        for _ in 0..4 {
            let digit = self.expect_or(|c| c.is_ascii_hexdigit(), otherwise)?;
            unit = unit * 16 + digit.to_digit(16).ok_or(otherwise)?;
        }
        Ok(unit)
    }

    /// The next character.
    fn peek(&self) -> Option<char> {
        self.text.get(self.at..)?.chars().next()
    }

    /// Takes the next character if `wanted` holds for it.
    fn accept(&mut self, wanted: impl Fn(char) -> bool) -> Option<char> {
        let next = self.peek().filter(|&c| wanted(c))?;
        self.at += next.len_utf8();
        Some(next)
    }

    /// Takes the next character, which has to be one that `wanted` holds for.
    fn expect(&mut self, wanted: impl Fn(char) -> bool) -> Result<char, Fault> {
        self.accept(wanted).ok_or_else(|| self.unexpected())
    }

    /// Like [`Reader::expect`], where another character is the fault `otherwise`.
    fn expect_or(&mut self, wanted: impl Fn(char) -> bool, otherwise: Fault) -> Result<char, Fault> {
        self.accept(wanted)
            .ok_or_else(|| if self.peek().is_some() { otherwise } else { self.unexpected() })
    }

    /// The fault of the next character, or of the end of the text.
    fn unexpected(&self) -> Fault {
        let kind = if self.peek().is_some() {
            FaultKind::Unexpected
        } else {
            FaultKind::UnexpectedEnd
        };
        Fault { kind, offset: self.at }
    }

    /// Starts the span of a value or a key here, and gives its index.
    fn open_span(&mut self) -> usize {
        self.spans.push(self.at..self.at);
        self.spans.len() - 1
    }

    /// Ends the span with this index here.
    fn close_span(&mut self, index: usize) {
        if let Some(span) = self.spans.get_mut(index) {
            span.end = self.at;
        }
    }
}

#[cfg(test)]
mod tests;
