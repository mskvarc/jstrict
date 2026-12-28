//! Walks through a value and everything in it.
//!
//! The nodes of a document lie in the order of a walk already, so `document` has a walk of its own for them. `parts` is
//! the one for a [`Value`], which goes from container to container.

mod parts;

use crate::{
    document::{Document, NodeWalk},
    value::Value,
    value_ref::{Target, ValueRef, walk::parts::PartWalk},
};
use alloc::string::String;
use core::{fmt, iter::FusedIterator};

/// The iterator of [`ValueRef::walk`](crate::ValueRef::walk): a value and then everything in it, in the order of the
/// text.
///
/// ```
/// use jstrict::Document;
///
/// let doc = Document::parse("[1, [2, 3], {}]")?;
/// let numbers = doc.root().walk().filter_map(|value| value.as_number());
/// assert_eq!(numbers.count(), 3);
/// # Ok::<(), jstrict::ParseError>(())
/// ```
#[derive(Clone)]
pub struct ValueRefWalk<'a> {
    /// The walk through what the value is a part of.
    walk: Walk<'a>,
}

/// A walk, by what holds the value.
#[derive(Clone)]
enum Walk<'a> {
    /// A document.
    Nodes(NodeWalk<'a>),
    /// A [`Value`], or an array or an object outside of one.
    Parts(PartWalk<'a>),
}

impl<'a> ValueRef<'a> {
    /// Visits this value and then every value inside it, each one once.
    ///
    /// They come in the order of the text, so a container comes before its contents. The walk keeps a list of open
    /// containers and doesn't recurse, so any depth is safe. The values come without their keys, and
    /// [`key`](crate::iter::ValueRefWalk::key) returns that of the last one.
    ///
    /// ```
    /// use jstrict::{Document, ValueRef};
    ///
    /// /// Whether an `f64` would change any number in it.
    /// fn has_number_without_f64<'a>(json: impl Into<ValueRef<'a>>) -> bool {
    ///     let mut numbers = json.into().walk().filter_map(|value| value.as_number());
    ///     numbers.any(|number| number.to_f64().is_none())
    /// }
    ///
    /// assert!(!has_number_without_f64(&Document::parse(
    ///     r#"{"a": [1.50, "x"]}"#
    /// )?));
    /// assert!(has_number_without_f64(&Document::parse(
    ///     r#"{"a": [1.50000000000000000001]}"#
    /// )?));
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// If you keep the iterator, [`path`](crate::iter::ValueRefWalk::path) tells you where the last value is:
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"links": [{"href": "https://example.org"}, 7]}"#)?;
    /// let mut found = Vec::new();
    /// let mut walk = doc.root().walk();
    /// while let Some(value) = walk.next() {
    ///     if value
    ///         .as_str()
    ///         .is_some_and(|text| text.starts_with("https://"))
    ///     {
    ///         found.push((walk.path(), value.location().map(|at| at.column())));
    ///     }
    /// }
    /// assert_eq!(found, [("/links/0/href".to_owned(), Some(21))]);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn walk(self) -> ValueRefWalk<'a> {
        ValueRefWalk {
            walk: match self.target() {
                Target::Node(node) => Walk::Nodes(NodeWalk::new(node)),
                Target::Value(_) | Target::Array(_) | Target::Object(_) => Walk::Parts(PartWalk::new(self)),
            },
        }
    }
}

impl Value {
    /// Visits this value and then every value inside it, each one once, as [`ValueRef::walk`](crate::ValueRef::walk)
    /// does.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let order = json!({"total": 12, "items": [{"price": 5}, {"price": 7}]});
    /// let numbers = order.walk().filter_map(|value| value.as_number()?.to_u64());
    /// assert_eq!(numbers.collect::<Vec<_>>(), [12, 5, 7]);
    /// ```
    #[must_use]
    pub fn walk(&self) -> ValueRefWalk<'_> {
        ValueRef::from(self).walk()
    }
}

impl Document {
    /// Visits the root and then every value inside it, each one once, as [`ValueRef::walk`](crate::ValueRef::walk)
    /// does.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse("[1,\n \"a\",\n [2]]")?;
    /// let numbers = doc.walk().filter(|value| value.as_number().is_some());
    /// let lines = numbers.filter_map(|number| Some(number.location()?.line()));
    /// assert_eq!(lines.collect::<Vec<_>>(), [1, 3]);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn walk(&self) -> ValueRefWalk<'_> {
        self.root().walk()
    }
}

impl<'a> ValueRefWalk<'a> {
    /// Returns the path from where the walk started to the value it returned last, as a JSON Pointer (RFC 6901).
    ///
    /// The path is empty for the starting value itself, before the first step and after the last one. Each call builds
    /// a new `String`, so a walk only pays for the paths you ask for.
    ///
    /// Members with a duplicate key have the same path. RFC 6901 section 4 leaves it undefined which of them such a
    /// path means. To tell them apart, use [`ValueRef::location`](crate::ValueRef::location).
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let routes = json!({"paths": {"/users": ["get", null]}});
    /// let mut walk = routes.walk();
    /// if walk.any(|value| value.is_null()) {
    ///     assert_eq!(walk.path(), "/paths/~1users/1");
    /// }
    /// ```
    #[must_use]
    pub fn path(&self) -> String {
        match &self.walk {
            Walk::Nodes(walk) => walk.path(),
            Walk::Parts(walk) => walk.path(),
        }
    }

    /// Returns the key of the value that the walk returned last, or `None` if it's an item of an array.
    ///
    /// It's also `None` for the starting value itself, before the first step and after the last one. This is the last
    /// step of the [`path`](ValueRefWalk::path), without building a string for it.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"unit": "C", "parts": [{"unit": "K"}]}"#)?;
    /// let mut units = Vec::new();
    /// let mut walk = doc.walk();
    /// while let Some(value) = walk.next() {
    ///     if walk.key() == Some("unit") {
    ///         units.extend(value.as_str());
    ///     }
    /// }
    /// assert_eq!(units, ["C", "K"]);
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    #[must_use]
    pub fn key(&self) -> Option<&'a str> {
        match &self.walk {
            Walk::Nodes(walk) => walk.key(),
            Walk::Parts(walk) => walk.key(),
        }
    }

    /// Returns how many arrays and objects there are around the value that the walk returned last, up to and including
    /// the starting value.
    ///
    /// It's 0 for the starting value itself, before the first step and after the last one.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let list = json!(["a", ["b", ["c"]]]);
    /// let mut walk = list.walk();
    /// let mut deepest = 0;
    /// while walk.next().is_some() {
    ///     deepest = deepest.max(walk.depth());
    /// }
    /// assert_eq!(deepest, 3);
    /// ```
    #[must_use]
    pub fn depth(&self) -> usize {
        match &self.walk {
            Walk::Nodes(walk) => walk.depth(),
            Walk::Parts(walk) => walk.depth(),
        }
    }
}

impl<'a> Iterator for ValueRefWalk<'a> {
    type Item = ValueRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<ValueRef<'a>> {
        match &mut self.walk {
            Walk::Nodes(walk) => walk.step().map(|node| ValueRef::new(Target::Node(node))),
            Walk::Parts(walk) => walk.step(),
        }
    }
}

impl FusedIterator for ValueRefWalk<'_> {}

/// `Debug` writes the path. Listing the remaining values would repeat each part once for every container around it,
/// which grows with the square of the depth.
impl fmt::Debug for ValueRefWalk<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValueRefWalk").field("path", &self.path()).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use crate::{document::Document, value::Value, value_ref::ValueRef};
    use alloc::{format, string::String, vec::Vec};

    /// Each value that a walk returns, with its path.
    fn steps(root: ValueRef<'_>) -> Vec<(String, String)> {
        let (mut walk, mut steps) = (root.walk(), Vec::new());
        assert_eq!(walk.path(), "");
        while let Some(value) = walk.next() {
            steps.push((walk.path(), value.to_string()));
        }
        assert!(walk.next().is_none() && walk.path().is_empty());
        assert_eq!((walk.key(), walk.depth()), (None, 0));
        steps
    }

    #[test]
    fn a_walk_gives_each_value_once_a_container_before_its_parts() {
        let text = r#"{"b":[1,[],[{}]],"a":{"":null,"":"x"},"b":2}"#;
        let expected = [
            ("", text),
            ("/b", "[1,[],[{}]]"),
            ("/b/0", "1"),
            ("/b/1", "[]"),
            ("/b/2", "[{}]"),
            ("/b/2/0", "{}"),
            ("/a", r#"{"":null,"":"x"}"#),
            ("/a/", "null"),
            ("/a/", r#""x""#),
            ("/b", "2"),
        ];
        let (document, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
        for root in [document.root(), ValueRef::from(&value)] {
            let steps = steps(root);
            assert_eq!(steps.iter().map(|(path, value)| (&**path, &**value)).collect::<Vec<_>>(), expected);
        }
        let inner = document.root().get_required("a").unwrap();
        assert!(steps(inner).iter().map(|(path, _)| &**path).eq(["", "/", "/"]));
    }

    #[test]
    fn a_walk_knows_the_key_and_the_depth_of_the_last_value() {
        let text = r#"{"b":[1,{"":2}],"b":{},"a~/":null}"#;
        let (document, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
        for root in [document.root(), ValueRef::from(&value)] {
            let mut walk = root.walk();
            assert_eq!((walk.key(), walk.depth()), (None, 0));
            let mut seen = Vec::new();
            while walk.next().is_some() {
                seen.push((walk.key(), walk.depth()));
            }
            let expected = [(None, 0), (Some("b"), 1), (None, 2), (None, 2), (Some(""), 3), (Some("b"), 1), (Some("a~/"), 1)];
            assert_eq!(seen, expected);
        }
    }

    /// The keys and pointers are the ones in RFC 6901 section 5.
    /// The parts of a value inside of a document are next to other ones, which don't belong to it.
    #[test]
    fn a_walk_from_inside_stays_inside() {
        let text = r#"{"x":0,"a":{"b":[1,{}],"\u0062":{"c":[]}},"y":[[],2]}"#;
        let (document, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
        let (mut walk, mut other) = (document.walk(), value.walk());
        while let (Some(part), Some(same)) = (walk.next(), other.next()) {
            let steps = steps(part);
            assert_eq!(steps, self::steps(same));
            assert_eq!(steps[0], (String::new(), part.to_string()));
            let mut inner = part.walk();
            inner.next();
            assert_eq!((inner.key(), inner.depth()), (None, 0));
        }
        assert!(walk.next().is_none() && other.next().is_none());
        assert!(walk.next().is_none() && walk.key().is_none() && walk.depth() == 0);
    }

    #[test]
    fn a_path_has_the_escapes_of_a_json_pointer() {
        let text = r#"{"foo":["bar","baz"],"":0,"a/b":1,"c%d":2,"e^f":3,"g|h":4,"i\\j":5,"k\"l":6," ":7,"m~n":8}"#;
        let document = Document::parse(text).unwrap();
        let paths: Vec<_> = steps(document.root()).into_iter().map(|(path, _)| path).collect();
        assert_eq!(
            paths,
            [
                "", "/foo", "/foo/0", "/foo/1", "/", "/a~1b", "/c%d", "/e^f", "/g|h", "/i\\j", "/k\"l", "/ ", "/m~0n"
            ]
        );
        assert_eq!(steps(Document::parse(r#"{"~1/~":0}"#).unwrap().root())[1].0, "/~01~1~0");
    }

    #[test]
    fn a_copy_of_a_walk_goes_on_from_the_same_position() {
        let value = Value::parse("[[1,2],3]").unwrap();
        let mut walk = ValueRef::from(&value).walk();
        assert_eq!(walk.nth(2).map(|value| value.to_string()).as_deref(), Some("1"));
        assert_eq!(format!("{walk:?}"), r#"ValueRefWalk { path: "/0/0", .. }"#);
        assert_eq!((walk.clone().count(), walk.count()), (2, 2));
    }
}
