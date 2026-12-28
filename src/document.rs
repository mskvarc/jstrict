//! A parsed text with the location of every value.
//!
//! `table` holds the nodes of the text, and `decoded` the strings that had an escape. `builder` writes both, in the
//! order of the text. `node_ref` is a value or a key of a document, and `children` goes through a container and `walk` through everything in it. `lookup`
//! finds the members of an object by key, and `checkpoints` works out lines and columns. `path` finds the path to where
//! a text breaks off.

mod builder;
mod checkpoints;
mod children;
mod decoded;
mod lookup;
mod node_list;
mod node_ref;
mod part;
mod path;
mod table;
mod walk;

pub(crate) use crate::document::{
    builder::TableBuilder,
    children::Children,
    decoded::Decoded,
    lookup::{Found, LargeObject},
    node_ref::NodeRef,
    table::{NONE, Node, NodeGroup, NodeKind, ROOT, Table, unquoted},
    walk::NodeWalk,
};

use crate::{document::checkpoints::Checkpoints, location::Location, span::Span};
use alloc::{string::String, vec::Vec};

/// A parsed JSON text. It's read-only, and it knows the location of every value in it.
///
/// A document owns its text and has no lifetime, so you can store it, return it and share it between threads. To share
/// one, put it in an `Arc<Document>` and pass `shared.root()` to functions that take `impl Into<ValueRef>`.
/// [`root`](Document::root) returns a [`ValueRef`](crate::ValueRef), which reads documents and [`Value`](crate::Value)s
/// alike.
///
/// # Memory
///
/// Besides the text, a document keeps 16 bytes for each value and each key. That list starts with space for one entry
/// per seven bytes of text plus eight more, for at most 64 KiB of the text. If a longer text needs more, it gets space
/// for as many entries as it will have if it goes on in the same way, plus an eighth. Unused space stays allocated until
/// you drop the document. Counting lines takes another 8 bytes per KiB of text. So a document of up to 64 KiB needs at
/// least about 3.3 times the memory of its text, plus 300 bytes. A longer one needs between 1.2 and 5 times as much as
/// its text, and the most if it has many short values.
///
/// If you parse with [`ParseOptions::max_depth`](crate::ParseOptions::max_depth) or
/// [`max_values`](crate::ParseOptions::max_values), it can be less, because the list then starts with space for at most
/// 4 KiB of text and doubles when it's full. The third time you look for a key in an object with many members, the
/// document builds an index over its keys and keeps it, which takes up to 33 bytes per key.
///
/// If you keep many small documents, they take less memory as values, or as one document over an array of all of them.
/// The README has numbers for a small text. Any release can change these numbers.
///
/// # A text on every line
///
/// Logs and exports often have one JSON text on each line, which is called NDJSON or JSON Lines. A line feed inside of
/// a string is always written as an escape, so `lines` cuts such a file in the right places, and a broken line costs
/// only itself:
///
/// ```
/// use jstrict::{Document, Error};
///
/// fn level(line: &str) -> Result<u8, Error> {
///     Ok(Document::parse(line)?.read_required("level")?)
/// }
///
/// let log = "{\"level\": 3}\n{\"level\": \n{\"level\": 5}\n";
/// let mut levels = log.lines().map(level);
/// assert_eq!(levels.next(), Some(Ok(3)));
/// assert!(levels.next().is_some_and(|broken| broken.is_err()));
/// assert_eq!(levels.next(), Some(Ok(5)));
/// ```
///
/// # Formatting and comparing
///
/// `Display` writes compact JSON, and `{:#}` indents it. Other flags have no effect. [`source`](Document::source)
/// returns the original text. `==` and `Hash` work as for [`Value`](crate::Value), so members with a duplicate key
/// match one to one, which departs from the letter of RFC 6902 section 4.6.
///
/// A document only counts lines when you ask for one, and it remembers the result, as it does with an index. That's why clippy's
/// `mutable_key_type` warns if you put a document or a [`ValueRef`](crate::ValueRef) in a set or use it as a map key.
/// Both are safe there, because `==` and `Hash` depend only on the JSON. To turn the warning off, add this line to your
/// `clippy.toml`:
///
/// ```toml
/// ignore-interior-mutability = ["..", "jstrict::Document"]
/// ```
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse(r#"{ "name": "Ada", "born": 1815 }"#)?;
/// let born = doc.root().get_required("born")?;
/// assert_eq!(u16::try_from(born)?, 1815);
/// assert_eq!(born.location().map(|at| at.column()), Some(26));
/// assert_eq!(doc.to_string(), r#"{"name":"Ada","born":1815}"#);
/// # Ok::<(), jstrict::Error>(())
/// ```
pub struct Document {
    /// The text.
    source: String,
    /// Its values and keys.
    table: Table,
    /// The objects with many members, in node order.
    large: Vec<LargeObject>,
    /// What lines and columns are counted from.
    checkpoints: Checkpoints,
}

impl Clone for Document {
    /// The copy counts lines and builds indexes from scratch.
    fn clone(&self) -> Self {
        Document {
            source: self.source.clone(),
            table: self.table.clone(),
            large: self.large.clone(),
            checkpoints: Checkpoints::new(self.source.len()),
        }
    }
}

impl Document {
    /// The document of the text `source`, for which the parser built `table` and its `large` objects.
    #[inline]
    pub(crate) fn new(source: String, table: Table, large: Vec<LargeObject>) -> Document {
        Document {
            checkpoints: Checkpoints::new(source.len()),
            source,
            table,
            large,
        }
    }

    /// Returns the text that was parsed, unchanged.
    ///
    /// For the text of a single value, use [`ValueRef::source`](crate::ValueRef::source).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[1, 2.0]")?;
    /// assert_eq!(doc.source(), "[1, 2.0]");
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[inline]
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Its nodes.
    #[inline]
    pub(crate) fn table(&self) -> &Table {
        &self.table
    }

    /// The text of `node`, which has to belong to this document. For a string or a key it comes without quotation marks
    /// and escapes.
    #[inline]
    pub(crate) fn text(&self, node: Node) -> &str {
        let text = self.table.text(&self.source, node);
        debug_assert!(text.is_some(), "{node:?} has no text");
        text.unwrap_or_default()
    }

    /// The text of `node`, which has to be a string or a key of this document, without quotation marks and escapes.
    #[inline]
    pub(crate) fn string(&self, node: Node) -> &str {
        self.table.string(&self.source, node)
    }

    /// The line and column of `span`, which has to start between two characters.
    pub(crate) fn location(&self, span: Span) -> Location {
        Location::behind(self.checkpoints.before(self.source.as_bytes(), span.start()), span)
    }
}
