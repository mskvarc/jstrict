//! The location of an [`Error`], which is that of the error inside or one that was added later.

#[cfg(feature = "serde")]
use crate::error::Details;
use crate::{
    error::{Error, Held},
    location::Location,
};
#[cfg(feature = "serde")]
use alloc::format;

impl Error {
    /// Returns the location in the text, or `None` if the JSON is a [`Value`](crate::Value) or the error isn't about
    /// JSON.
    ///
    /// If [`or_at`](Error::or_at) has added it, only this method returns it, and the error inside still has none.
    ///
    /// ```
    /// use jstrict::{Error, Value};
    ///
    /// if let Err(error) = Value::parse("[1,\n}").map_err(Error::from) {
    ///     assert!(error.location().is_some());
    /// }
    /// ```
    #[doc(alias = "line")]
    #[doc(alias = "column")]
    #[must_use]
    pub fn location(&self) -> Option<Location> {
        let own = match &self.details.held {
            Held::Parse(error) => Some(error.location()),
            Held::Shape(error) => error.location(),
            Held::Canonical(error) => error.location(),
            Held::InvalidNumber(_) | Held::NonFinite(_) => None,
            #[cfg(feature = "serde")]
            Held::Serde(_) => None,
        };
        own.or(self.details.added)
    }

    /// Adds the location that `locate` finds, if the error doesn't have one yet.
    ///
    /// Use it where you know which value an error is about and the error doesn't. That's the case for a text inside of a
    /// string, for example. An error that has a location keeps it, and `locate` isn't called. So you can do this at
    /// every level on the way out, and the innermost value counts. If `locate` returns `None`, as it does for a
    /// [`Value`](crate::Value), the error stays as it is.
    ///
    /// ```
    /// use jstrict::{Document, Error, NumberBuf, ValueRef};
    ///
    /// /// Reads a price that's written as a string.
    /// fn price(json: ValueRef<'_>) -> Result<NumberBuf, Error> {
    ///     let text: &str = json.try_into()?;
    ///     text.parse()
    ///         .map_err(|error| Error::from(error).or_at(|| json.location()))
    /// }
    ///
    /// let doc = Document::parse(r#"["12.50", "12,50"]"#)?;
    /// let prices = doc.root().one_or_many().map(price);
    /// if let Err(error) = prices.collect::<Result<Vec<_>, _>>() {
    ///     assert_eq!(
    ///         error.to_string(),
    ///         "the text is not a JSON number from byte 2 on at line 1, column 11"
    ///     );
    /// }
    /// # Ok::<(), jstrict::ParseError>(())
    /// ```
    ///
    /// # In your own deserializer
    ///
    /// A serde deserializer that you write over a [`ValueRef`](crate::ValueRef), for example to rename members, can have
    /// `jstrict::Error` as its `Error`. Call this on what each value returns, and an error about a field has the
    /// location of the field. For an error about a key, pass
    /// [`Member::key_location`](crate::Member::key_location).
    ///
    /// Don't wrap the error in a type of your own there. A buffer of serde, such as the one behind `serde(flatten)`,
    /// can only return a decimal to a [`NumberBuf`](crate::NumberBuf) or a [`Value`](crate::Value) if the error is this
    /// one.
    #[must_use]
    pub fn or_at(mut self, locate: impl FnOnce() -> Option<Location>) -> Error {
        if self.location().is_none() {
            self.details.added = locate();
            #[cfg(feature = "serde")]
            if let Details {
                held: Held::Serde(message),
                added: Some(location),
            } = &mut *self.details
            {
                message.remove_end(&format!(" at {location}"));
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "serde")]
    use crate::serde::from_value;
    use crate::{
        canonical,
        error::Error,
        location::Location,
        number::{InvalidNumber, NonFinite},
        shape_error::ShapeError,
        span::Span,
        value::Value,
    };
    use alloc::{format, string::ToString};

    #[test]
    fn an_error_without_a_location_takes_one_and_keeps_it() {
        let at = |line: usize| Some(Location::new(&"\n".repeat(line), Span::new(line - 1, line)));
        let errors = [
            Error::from(ShapeError::missing_key("id", None)),
            Error::from(canonical::to_string(&Value::parse(r#"{"a": 1, "a": 2}"#).unwrap()).unwrap_err()),
            Error::from(InvalidNumber::new(2)),
            Error::from(NonFinite::new()),
            #[cfg(feature = "serde")]
            from_value::<bool>(&Value::from(7)).unwrap_err(),
        ];
        for error in errors {
            let located = error.clone().or_at(|| None).or_at(|| at(2)).or_at(|| at(3));
            assert_eq!((located.kind(), located.location()), (error.kind(), at(2)));
            assert_eq!(located.to_string(), format!("{error} at line 2, column 1"));
            assert_eq!(format!("{located:#}"), error.to_string());
            assert_eq!(located.redacted().to_string(), format!("{} at line 2, column 1", error.redacted()));
            assert_eq!(located.shape_error(), error.shape_error());
            assert_ne!(located, error);
        }
        let parse = Error::from(Value::parse("x").unwrap_err());
        assert_eq!(parse.clone().or_at(|| at(2)), parse);
    }
}
