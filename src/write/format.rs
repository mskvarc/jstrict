//! The layouts of written JSON.

use crate::{value_ref::ValueRef, write::whitespace::Lines};

/// The layout of written JSON: compact, or indented with one item or member per line.
///
/// The layouts only differ in whitespace. Neither of them changes the order of members, a duplicate key or the text of
/// a number. Both keep an empty array or object on one line.
///
/// ```
/// use jstrict::{Format, json};
///
/// const TABS: Format = Format::pretty().indent_tabs(1);
///
/// let value = json!({"a": [1], "b": {}});
/// assert_eq!(value.format(&Format::compact()).to_string(), r#"{"a":[1],"b":{}}"#);
/// assert_eq!(value.format(&TABS).to_string(), "{\n\t\"a\": [\n\t\t1\n\t],\n\t\"b\": {}\n}");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    /// Where lines break.
    layout: Layout,
}

/// Where the lines of written JSON break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// Nowhere.
    Compact,
    /// Before each item and member, and before the bracket that ends them.
    Indented(Lines),
}

impl Format {
    /// Everything on one line without any whitespace, which is what `{}` writes.
    ///
    /// ```
    /// use jstrict::{Format, json};
    ///
    /// assert_eq!(json!({"a": 1}).format(&Format::compact()).to_string(), r#"{"a":1}"#);
    /// ```
    #[must_use]
    pub const fn compact() -> Format {
        Format { layout: Layout::Compact }
    }

    /// Each item and member on its own line, indented by 2 spaces per level, which is what `{:#}` writes.
    ///
    /// ```
    /// use jstrict::{Format, json};
    ///
    /// assert_eq!(json!({"a": 1}).format(&Format::pretty()).to_string(), "{\n  \"a\": 1\n}");
    /// ```
    #[must_use]
    pub const fn pretty() -> Format {
        Format::compact().indent_spaces(2)
    }

    /// Each item and member on its own line, indented by `width` spaces per level. With 0 there are line breaks but no
    /// indentation.
    ///
    /// ```
    /// use jstrict::{Format, json};
    ///
    /// assert_eq!(
    ///     json!([1])
    ///         .format(&Format::pretty().indent_spaces(4))
    ///         .to_string(),
    ///     "[\n    1\n]"
    /// );
    /// ```
    #[must_use]
    pub const fn indent_spaces(mut self, width: u8) -> Format {
        self.layout = Layout::Indented(Lines { with: b' ', width });
        self
    }

    /// Each item and member on its own line, indented by `width` tabs per level. With 0 there are line breaks but no
    /// indentation.
    ///
    /// ```
    /// use jstrict::{Format, json};
    ///
    /// assert_eq!(
    ///     json!([1])
    ///         .format(&Format::pretty().indent_tabs(1))
    ///         .to_string(),
    ///     "[\n\t1\n]"
    /// );
    /// ```
    #[must_use]
    pub const fn indent_tabs(mut self, width: u8) -> Format {
        self.layout = Layout::Indented(Lines { with: b'\t', width });
        self
    }

    /// Where the lines break.
    pub(super) fn layout(&self) -> Layout {
        self.layout
    }
}

/// A value that `Display` writes in the layout of a [`Format`]. You get it from [`Value::format`](crate::Value::format)
/// and [`ValueRef::format`]. The flags of `Display` have no effect.
///
/// ```
/// use jstrict::{Format, json};
///
/// let value = json!([1]);
/// let page = format!("<pre>{}</pre>", value.format(&Format::pretty()));
/// assert_eq!(page, "<pre>[\n  1\n]</pre>");
/// ```
#[derive(Clone, Debug)]
pub struct Formatted<'a> {
    /// The value.
    value: ValueRef<'a>,
    /// The layout.
    format: Format,
}

impl<'a> Formatted<'a> {
    /// `value` in the layout of `format`.
    pub(super) const fn new(value: ValueRef<'a>, format: Format) -> Formatted<'a> {
        Formatted { value, format }
    }

    /// The value and the layout to write it in.
    pub(super) const fn parts(&self) -> (ValueRef<'a>, &Format) {
        (self.value, &self.format)
    }
}

#[cfg(test)]
mod tests {
    use crate::write::Format;

    #[test]
    fn an_indent_makes_any_format_an_indented_one() {
        assert_eq!(Format::compact().indent_spaces(2), Format::pretty());
        assert_eq!(Format::compact().indent_tabs(3), Format::pretty().indent_tabs(3));
        assert_ne!(Format::pretty().indent_tabs(2), Format::pretty());
        assert_ne!(Format::compact(), Format::pretty());
    }
}
