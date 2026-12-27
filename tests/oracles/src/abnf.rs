//! The grammars of the standards as the standards have them, in the notation of RFC 5234.
//!
//! Every other reference is somebody's reading of a grammar. This follows the text itself, so it judges the reader in
//! [`reference`](mod@crate::reference), the paths that jstrict gives, and what counts as UTF-8. It tries every way through a
//! grammar at once and is far too slow for anything but short texts.

use std::{
    collections::{BTreeSet, HashMap},
    iter::{once, successors},
};

/// The rules of RFC 5234 appendix B.1 that the other grammars use.
const CORE: &str = include_str!("../../data/abnf/rfc-5234.abnf");

/// A grammar.
#[derive(Clone, Debug)]
pub struct Grammar {
    /// What each rule stands for, by its name in lower case.
    rules: HashMap<String, Element>,
}

/// A part of a rule. The sections are those of RFC 5234.
#[derive(Clone, Debug)]
enum Element {
    /// Section 3.2: one of several.
    AnyOf(Vec<Element>),
    /// Section 3.1: one after the other. A text in quotation marks and a value with dots are such lists too.
    All(Vec<Element>),
    /// Sections 3.6 to 3.8: one element so many times, at least and at most.
    Repeated(usize, Option<usize>, Box<Element>),
    /// Section 2.3 and 3.4: one symbol from the first to the last.
    Symbol(u32, u32),
    /// Section 2.1: what another rule stands for.
    Rule(String),
}

impl Grammar {
    /// The grammar of a JSON text, from RFC 8259 sections 2 to 7. Its symbols are the characters of the text.
    #[must_use]
    pub fn json() -> Grammar {
        Grammar::read(include_str!("../../data/abnf/rfc-8259.abnf"))
    }

    /// The grammar of a JSON Pointer, from RFC 6901 section 3. Its symbols are the characters of the pointer.
    #[must_use]
    pub fn json_pointer() -> Grammar {
        Grammar::read(include_str!("../../data/abnf/rfc-6901.abnf"))
    }

    /// The grammar of UTF-8, from RFC 3629 section 4. Its symbols are bytes.
    #[must_use]
    pub fn utf_8() -> Grammar {
        Grammar::read(include_str!("../../data/abnf/rfc-3629.abnf"))
    }

    /// Reads the rules of a text. A line that starts with a space goes on with the rule in front of it.
    fn read(text: &str) -> Grammar {
        let mut rules: Vec<String> = Vec::new();
        for line in CORE.lines().chain(text.lines()) {
            let line = line.split_once(';').map_or(line, |(line, _comment)| line);
            match rules.last_mut() {
                Some(rule) if line.starts_with(' ') => rule.push_str(line),
                Some(_) | None => rules.push(line.to_owned()),
            }
        }
        let rules = rules.iter().filter_map(|rule| rule.split_once('='));
        Grammar {
            rules: rules
                .map(|(name, elements)| (name.trim().to_lowercase(), Notation(elements.trim_start()).any_of()))
                .collect(),
        }
    }

    /// Whether `rule` stands for all of `symbols`. If not, this is how many of them can be the start of a longer text of the
    /// rule, so the symbol behind them is the first that is wrong.
    ///
    /// # Errors
    ///
    /// That number.
    pub fn matches(&self, rule: &str, symbols: &[u32]) -> Result<(), usize> {
        let mut furthest = 0;
        let ends = self.ends(&Element::Rule(rule.to_lowercase()), symbols, &BTreeSet::from([0]), &mut furthest);
        if ends.contains(&symbols.len()) { Ok(()) } else { Err(furthest) }
    }

    /// Every place where `element` can end that starts at one of `starts`. `furthest` is the last place at which a symbol was
    /// asked for.
    fn ends(&self, element: &Element, symbols: &[u32], starts: &BTreeSet<usize>, furthest: &mut usize) -> BTreeSet<usize> {
        if starts.is_empty() {
            return BTreeSet::new();
        }
        match element {
            Element::AnyOf(elements) => elements.iter().flat_map(|element| self.ends(element, symbols, starts, furthest)).collect(),
            Element::All(elements) => elements
                .iter()
                .fold(starts.clone(), |starts, element| self.ends(element, symbols, &starts, furthest)),
            Element::Repeated(least, most, element) => {
                let mut found = BTreeSet::new();
                let mut starts = starts.clone();
                for count in 0.. {
                    if count >= *least {
                        // A place that was there before leads to nothing new.
                        starts.retain(|start| found.insert(*start));
                    }
                    if starts.is_empty() || most.is_some_and(|most| count >= most) {
                        break;
                    }
                    starts = self.ends(element, symbols, &starts, furthest);
                }
                found
            }
            Element::Symbol(first, last) => {
                *furthest = starts.last().copied().unwrap_or_default().max(*furthest);
                let is_symbol = |start: &&usize| symbols.get(**start).is_some_and(|symbol| (first..=last).contains(&symbol));
                starts.iter().filter(is_symbol).map(|start| start + 1).collect()
            }
            Element::Rule(name) => match self.rules.get(name) {
                Some(element) => self.ends(element, symbols, starts, furthest),
                None => BTreeSet::new(),
            },
        }
    }

    /// The rules that are named and not there.
    #[cfg(test)]
    fn missing(&self) -> Vec<&str> {
        let mut open: Vec<&Element> = self.rules.values().collect();
        let mut missing = Vec::new();
        while let Some(element) = open.pop() {
            match element {
                Element::AnyOf(elements) | Element::All(elements) => open.extend(elements),
                Element::Repeated(_, _, element) => open.push(element),
                Element::Rule(name) if !self.rules.contains_key(name) => missing.push(name.as_str()),
                Element::Rule(_) | Element::Symbol(..) => {}
            }
        }
        missing
    }
}

/// The rest of a rule that is being read.
struct Notation<'a>(&'a str);

impl Notation<'_> {
    /// `alternation`: concatenations with `/` between them.
    fn any_of(&mut self) -> Element {
        let mut elements = vec![self.all()];
        while self.accept("/") {
            elements.push(self.all());
        }
        Element::AnyOf(elements)
    }

    /// `concatenation`: repetitions up to the end of the group.
    fn all(&mut self) -> Element {
        Element::All(successors(self.repeated(), |_| self.repeated()).collect())
    }

    /// `repetition`: an element with a number, or with `*` between the least and the most, in front of it.
    fn repeated(&mut self) -> Option<Element> {
        if self.0.is_empty() || self.0.starts_with([')', ']', '/']) {
            return None;
        }
        let count = |number: u32| usize::try_from(number).unwrap_or(usize::MAX);
        let number = self.number(10).map(count);
        let (least, most) = if self.accept("*") {
            (number.unwrap_or(0), self.number(10).map(count))
        } else {
            (number.unwrap_or(1), Some(number.unwrap_or(1)))
        };
        Some(Element::Repeated(least, most, Box::new(self.element())))
    }

    /// `element`: a group, an option, a value, a text or the name of a rule.
    fn element(&mut self) -> Element {
        if self.accept("(") {
            let element = self.any_of();
            self.accept(")");
            return element;
        }
        if self.accept("[") {
            let element = self.any_of();
            self.accept("]");
            return Element::Repeated(0, Some(1), Box::new(element));
        }
        if self.accept("%x") {
            return self.value();
        }
        if let Some((text, rest)) = self.0.strip_prefix('"').and_then(|text| text.split_once('"')) {
            self.0 = rest.trim_start();
            // Section 2.3: a text in quotation marks stands for both cases of its letters.
            let cases = |c: char| [c.to_ascii_lowercase(), c.to_ascii_uppercase()].map(|c| Element::Symbol(c.into(), c.into()));
            return Element::All(text.chars().map(|c| Element::AnyOf(cases(c).into())).collect());
        }
        let end = self.0.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(self.0.len());
        let (name, rest) = self.0.split_at(end);
        assert!(!name.is_empty(), "no element: {}", self.0);
        self.0 = rest.trim_start();
        Element::Rule(name.to_lowercase())
    }

    /// `hex-val`: a number, a range of them with `-`, or several with `.` between them.
    fn value(&mut self) -> Element {
        let first = self.number(16).unwrap_or_default();
        if self.accept("-") {
            return Element::Symbol(first, self.number(16).unwrap_or_default());
        }
        let mut values = vec![first];
        while self.accept(".") {
            values.extend(self.number(16));
        }
        Element::All(values.into_iter().map(|value| Element::Symbol(value, value)).collect())
    }

    /// Takes a number, if one is next.
    fn number(&mut self, radix: u32) -> Option<u32> {
        let end = self.0.find(|c: char| !c.is_digit(radix)).unwrap_or(self.0.len());
        let (digits, rest) = self.0.split_at(end);
        let number = u32::from_str_radix(digits, radix).ok()?;
        self.0 = rest.trim_start();
        Some(number)
    }

    /// Takes `token` and the spaces behind it, if it is next.
    fn accept(&mut self, token: &str) -> bool {
        let rest = self.0.strip_prefix(token);
        self.0 = rest.map_or(self.0, str::trim_start);
        rest.is_some()
    }
}

/// The characters of a text as symbols.
#[must_use]
pub fn characters(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}

/// The offset in bytes of each character of a text, and its length.
#[must_use]
pub fn offsets(text: &str) -> Vec<usize> {
    text.char_indices().map(|(offset, _)| offset).chain(once(text.len())).collect()
}

#[cfg(test)]
mod tests;
