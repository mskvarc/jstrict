//! jstrict and other JSON parsers behind one interface, and slow references that the tests and fuzz targets compare them
//! with.
//!
//! [`reference`](mod@reference) follows the grammar of RFC 8259 rule by rule and decides what is right. Each of [`parsers::PARSERS`] is
//! compared with it by [`Parser::differences`](parsers::Parser::differences), over the same neutral form of a value, a
//! list of [`Event`](event::Event)s. Where a parser is known to depart from the standard, or to stop at a limit, it has
//! a [`Departure`](difference::Departure) that says so. Anything else that differs is a fault.
//!
//! [`abnf`] follows the grammars of the standards as they are written there, and judges that reader. It is too slow for all
//! but short texts.
//!
//! [`layout`], [`equality`], [`canonical`](mod@canonical) and [`float_text`] are references in the same sense, for writing,
//! for `==`, for RFC 8785 and for the text of floats. [`pointer`] follows a path by RFC 6901. [`pairs`] makes texts to compare, [`edits`] changes values in every way there is, and [`representations`] compares a
//! document of jstrict with its value, through every method that reads them. [`subject::SUBJECT`] says what the test suites
//! judge.

pub mod abnf;
pub mod canonical;
pub mod difference;
pub mod edits;
pub mod equality;
pub mod event;
pub mod float_text;
pub mod layout;
pub mod pairs;
pub mod parsers;
pub mod pointer;
pub mod reference;
pub mod representations;
pub mod subject;
