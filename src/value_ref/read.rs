//! Reads a member into a Rust type: the lookup and the conversion in one step.

use crate::{
    document::Document,
    shape_error::ShapeError,
    value::{Object, Value},
    value_ref::{ObjectRef, ValueRef},
};

impl<'a> ValueRef<'a> {
    /// Reads the member `key` into a Rust type. It's an error if the value isn't an object, or if the member is missing
    /// or a duplicate.
    ///
    /// This is [`get_required`](ValueRef::get_required) and `TryFrom` in one step. It works for all the types that
    /// [`ValueRef`] lists, and for your own if they implement `TryFrom<ValueRef<'_>>`, even with an error type of your
    /// own. Use `Vec<T>` for a list, `BTreeMap<String, T>` for an object with arbitrary keys, and `Option<T>` for a
    /// member that has to exist but can be `null`.
    ///
    /// You can't read a plain [`Value`] or [`RawValue`](crate::RawValue) this way, because those conversions never
    /// fail. For any JSON as it is, call `get_required(key)?` and then [`to_value`](ValueRef::to_value) or
    /// [`raw`](ValueRef::raw). `Option<Value>` does work, with `None` for `null`.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"id": "a7", "quantity": 2, "tags": ["new"]}"#)?;
    /// let order = doc.root();
    /// let id: &str = order.read_required("id")?;
    /// let quantity: u32 = order.read_required("quantity")?;
    /// let tags: Vec<&str> = order.read_required("tags")?;
    /// assert_eq!((id, quantity, tags), ("a7", 2, vec!["new"]));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_required`](ValueRef::get_required), or the error of the conversion.
    pub fn read_required<T>(self, key: &str) -> Result<T, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ObjectRef::try_from(self)?.read_required(key)
    }

    /// Reads the member `key` into a Rust type, or returns `None` if it's missing or `null`. It's an error if the value
    /// isn't an object, or if the key is a duplicate.
    ///
    /// serde reads an `Option<T>` field the same way. If you need to tell a missing member from `null`, use
    /// [`get_optional`](ValueRef::get_optional). For any JSON as it is, use `get_optional(key)?.map(Value::from)`.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let doc = Document::parse(r#"{"note": null, "city": "Turin"}"#)?;
    /// let order = doc.root();
    /// assert_eq!(order.read_optional::<String>("note")?, None);
    /// assert_eq!(order.read_optional::<String>("street")?, None);
    /// assert_eq!(order.read_optional("city")?, Some("Turin"));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_optional`](ValueRef::get_optional), or the error of the conversion.
    pub fn read_optional<T>(self, key: &str) -> Result<Option<T>, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ObjectRef::try_from(self)?.read_optional(key)
    }
}

impl<'a> ObjectRef<'a> {
    /// Reads the member `key` into a Rust type. It's an error if the member is missing or a duplicate.
    ///
    /// This is [`get_required`](ObjectRef::get_required) and `TryFrom` in one step, for the same types as
    /// [`ValueRef::read_required`].
    ///
    /// ```
    /// use jstrict::{Document, ObjectRef, ShapeErrorKind};
    ///
    /// let doc = Document::parse(r#"{"name": "roof", "port": 70000}"#)?;
    /// let sensor = ObjectRef::try_from(doc.root())?;
    /// assert_eq!(sensor.read_required::<String>("name")?, "roof");
    /// if let Err(error) = sensor.read_required::<u16>("port") {
    ///     assert_eq!(error.kind(), ShapeErrorKind::UnrepresentableNumber);
    /// }
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_required`](ObjectRef::get_required), or the error of the conversion.
    pub fn read_required<T>(self, key: &str) -> Result<T, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        T::try_from(self.get_required(key)?)
    }

    /// Reads the member `key` into a Rust type, or returns `None` if it's missing or `null`. It's an error if the key
    /// is a duplicate.
    ///
    /// serde reads an `Option<T>` field the same way. If you need to tell a missing member from `null`, use
    /// [`get_optional`](ObjectRef::get_optional). This is how you read an object inside one that can be missing:
    ///
    /// ```
    /// use jstrict::{Document, Error, ObjectRef};
    ///
    /// fn city(user: ObjectRef<'_>) -> Result<Option<&str>, Error> {
    ///     let Some(address) = user.read_optional::<ObjectRef>("address")? else {
    ///         return Ok(None);
    ///     };
    ///     Ok(address.read_optional("city")?)
    /// }
    ///
    /// let doc = Document::parse(r#"[{"address": {"city": "Turin"}}, {"address": null}, {}]"#)?;
    /// let users = doc.root().as_array().into_iter().flatten();
    /// let cities = users
    ///     .map(|user| city(user.try_into()?))
    ///     .collect::<Result<Vec<_>, Error>>()?;
    /// assert_eq!(cities, [Some("Turin"), None, None]);
    /// # Ok::<(), Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_optional`](ObjectRef::get_optional), or the error of the conversion.
    pub fn read_optional<T>(self, key: &str) -> Result<Option<T>, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        match self.get_optional(key)? {
            Some(value) if !value.is_null() => T::try_from(value).map(Some),
            Some(_) | None => Ok(None),
        }
    }
}

impl Document {
    /// Reads the member `key` into a Rust type. It's an error if the root isn't an object, or if the member is missing
    /// or a duplicate.
    ///
    /// It's [`ValueRef::read_required`] on the [`root`](Document::root). A `&str` and other types with a lifetime
    /// borrow from the document.
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let order = Document::parse(r#"{"id": "a7", "quantity": 2}"#)?;
    /// let id: &str = order.read_required("id")?;
    /// let quantity: u32 = order.read_required("quantity")?;
    /// assert_eq!((id, quantity), ("a7", 2));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::get_required`], or the error of the conversion.
    pub fn read_required<'a, T>(&'a self, key: &str) -> Result<T, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        self.root().read_required(key)
    }

    /// Reads the member `key` into a Rust type, or returns `None` if it's missing or `null`. It's an error if the root
    /// isn't an object, or if the key is a duplicate.
    ///
    /// It's [`ValueRef::read_optional`] on the [`root`](Document::root).
    ///
    /// ```
    /// use jstrict::Document;
    ///
    /// let order = Document::parse(r#"{"id": "a7", "note": null}"#)?;
    /// assert_eq!(order.read_optional::<&str>("note")?, None);
    /// assert_eq!(order.read_optional("quantity")?.unwrap_or(1_u32), 1);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`ValueRef::get_optional`], or the error of the conversion.
    pub fn read_optional<'a, T>(&'a self, key: &str) -> Result<Option<T>, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        self.root().read_optional(key)
    }
}

impl Value {
    /// Reads the member `key` into a Rust type. It's an error if the value isn't an object, or if the member is missing
    /// or a duplicate.
    ///
    /// This is [`get_required`](Value::get_required) and `TryFrom` in one step, for the same types as
    /// [`ValueRef::read_required`]. A `&str` and other types with a lifetime borrow from the value.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let config = json!({"host": "localhost", "server": {"port": 8080}});
    /// let host: &str = config.read_required("host")?;
    /// let port: u16 = config.get_required("server")?.read_required("port")?;
    /// assert_eq!((host, port), ("localhost", 8080));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_required`](Value::get_required), or the error of the conversion.
    pub fn read_required<'a, T>(&'a self, key: &str) -> Result<T, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ValueRef::from(self).read_required(key)
    }

    /// Reads the member `key` into a Rust type, or returns `None` if it's missing or `null`. It's an error if the value
    /// isn't an object, or if the key is a duplicate.
    ///
    /// serde reads an `Option<T>` field the same way. If you need to tell a missing member from `null`, use
    /// [`get_optional`](Value::get_optional).
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let config = json!({"port": null});
    /// assert_eq!(config.read_optional("port")?.unwrap_or(8080_u16), 8080);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_optional`](Value::get_optional), or the error of the conversion.
    pub fn read_optional<'a, T>(&'a self, key: &str) -> Result<Option<T>, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ValueRef::from(self).read_optional(key)
    }
}

impl Object {
    /// Reads the member `key` into a Rust type. It's an error if the member is missing or a duplicate.
    ///
    /// This is [`get_required`](Object::get_required) and `TryFrom` in one step, for the same types as
    /// [`ValueRef::read_required`]. A `&str` and other types with a lifetime borrow from the object.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let point = Object::from([("x", 3), ("y", 4)]);
    /// let (x, y): (u32, u32) = (point.read_required("x")?, point.read_required("y")?);
    /// assert_eq!(x + y, 7);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_required`](Object::get_required), or the error of the conversion.
    pub fn read_required<'a, T>(&'a self, key: &str) -> Result<T, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ObjectRef::from(self).read_required(key)
    }

    /// Reads the member `key` into a Rust type, or returns `None` if it's missing or `null`. It's an error if the key
    /// is a duplicate.
    ///
    /// serde reads an `Option<T>` field the same way. If you need to tell a missing member from `null`, use
    /// [`get_optional`](Object::get_optional).
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let person = Object::from([("name", "Ada")]);
    /// assert_eq!(person.read_optional("name")?, Some("Ada"));
    /// assert_eq!(person.read_optional::<u16>("born")?, None);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Same as [`get_optional`](Object::get_optional), or the error of the conversion.
    pub fn read_optional<'a, T>(&'a self, key: &str) -> Result<Option<T>, T::Error>
    where
        T: TryFrom<ValueRef<'a>>,
        T::Error: From<ShapeError>,
    {
        ObjectRef::from(self).read_optional(key)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        document::Document,
        shape_error::{ShapeError, ShapeErrorKind},
        value::Value,
        value_ref::{ObjectRef, ValueRef},
    };
    use alloc::string::String;

    /// A caller's own type, with an error of its own.
    #[derive(Debug, PartialEq)]
    struct City(String);

    /// Why there's no [`City`].
    #[derive(Debug, PartialEq)]
    enum NoCity {
        /// The JSON has another shape.
        Shape(ShapeErrorKind),
        /// It has no name.
        Empty,
    }

    impl From<ShapeError> for NoCity {
        fn from(error: ShapeError) -> NoCity {
            NoCity::Shape(error.kind())
        }
    }

    impl TryFrom<ValueRef<'_>> for City {
        type Error = NoCity;

        fn try_from(value: ValueRef<'_>) -> Result<City, NoCity> {
            match <&str>::try_from(value)? {
                "" => Err(NoCity::Empty),
                name => Ok(City(name.into())),
            }
        }
    }

    /// One member of each sort: a good one, a `null`, a duplicate key, and two that aren't a city.
    const TEXT: &str = r#"{"city": "Turin", "null": null, "two": "a", "two": "b", "empty": "", "number": 7}"#;

    #[test]
    fn a_member_is_read_or_the_error_says_whether_the_lookup_or_the_conversion_failed() {
        let (document, value) = (Document::parse(TEXT).unwrap(), Value::parse(TEXT).unwrap());
        let object = value.as_object().unwrap();
        let turin = || City("Turin".into());
        for (key, required, optional) in [
            ("city", Ok(turin()), Ok(Some(turin()))),
            ("none", Err(NoCity::Shape(ShapeErrorKind::MissingKey)), Ok(None)),
            ("null", Err(NoCity::Shape(ShapeErrorKind::WrongKind)), Ok(None)),
            (
                "two",
                Err(NoCity::Shape(ShapeErrorKind::DuplicateKey)),
                Err(NoCity::Shape(ShapeErrorKind::DuplicateKey)),
            ),
            ("empty", Err(NoCity::Empty), Err(NoCity::Empty)),
            (
                "number",
                Err(NoCity::Shape(ShapeErrorKind::WrongKind)),
                Err(NoCity::Shape(ShapeErrorKind::WrongKind)),
            ),
        ] {
            for root in [document.root(), ValueRef::from(&value)] {
                assert_eq!((&root.read_required(key), &root.read_optional(key)), (&required, &optional), "{key}");
            }
            let members = ObjectRef::from(object);
            assert_eq!((&members.read_required(key), &members.read_optional(key)), (&required, &optional), "{key}");
            assert_eq!((&value.read_required(key), &value.read_optional(key)), (&required, &optional), "{key}");
            assert_eq!((&object.read_required(key), &object.read_optional(key)), (&required, &optional), "{key}");
        }
    }

    #[test]
    fn a_member_of_what_is_no_object_is_an_error() {
        let value = Value::from(true);
        let kinds = |error: ShapeError| (error.expected(), error.found());
        assert_eq!(
            value.read_required::<bool>("a").map_err(kinds).err(),
            value.get_required("a").map_err(kinds).err()
        );
        assert_eq!(
            value.read_optional::<bool>("a").map_err(kinds),
            value.get_optional("a").map(|_| None).map_err(kinds)
        );
    }
}
