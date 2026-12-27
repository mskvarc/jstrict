//! Lookups by key in a value that has to be an object.

use crate::{
    kind::Kind,
    shape_error::ShapeError,
    value::{Object, ObjectGetAll, Value},
};

impl Value {
    /// Returns the value of the only member with the key. The value you call it on has to be an object with that
    /// member.
    ///
    /// You get the value itself, to compare it, copy it or step into the next object. To read it into a Rust type, use
    /// [`read_required`](Value::read_required).
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let config = json!({"server": {"port": 8080}});
    /// let port = config.get_required("server")?.get_required("port")?;
    /// assert_eq!(*port, json!(8080));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind), [`MissingKey`](crate::ShapeErrorKind::MissingKey) or
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required(&self, key: &str) -> Result<&Value, ShapeError> {
        self.object()?.get_required(key)
    }

    /// Same as [`get_required`](Value::get_required), but lets you change the value.
    ///
    /// To add or remove members and items, turn it into a `&mut Object` or a `&mut Array` with `try_into` and use their
    /// methods.
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut config = json!({"server": {"port": 80}});
    /// *config.get_required_mut("server")?.get_required_mut("port")? = 8080.into();
    ///
    /// let server: &mut Object = config.get_required_mut("server")?.try_into()?;
    /// server.insert("host", "localhost");
    /// assert_eq!(
    ///     config,
    ///     json!({"server": {"port": 8080, "host": "localhost"}})
    /// );
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind), [`MissingKey`](crate::ShapeErrorKind::MissingKey) or
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required_mut(&mut self, key: &str) -> Result<&mut Value, ShapeError> {
        self.object_mut()?.get_required_mut(key)
    }

    /// Returns the value of the only member with the key, or `None` if there isn't one. The value you call it on has to
    /// be an object.
    ///
    /// A member with the value `null` exists, so you get `Some` for it. [`read_optional`](Value::read_optional) treats
    /// `null` like a missing member, and reads into a Rust type.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let changes = json!({"note": null, "total": 12});
    /// assert_eq!(changes.get_optional("note")?, Some(&json!(null)));
    /// assert_eq!(changes.get_optional("tags")?, None);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    #[doc(alias = "get")]
    pub fn get_optional(&self, key: &str) -> Result<Option<&Value>, ShapeError> {
        self.object()?.get_optional(key)
    }

    /// Same as [`get_optional`](Value::get_optional), but lets you change the value.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut order = json!({"note": "call first"});
    /// if let Some(note) = order.get_optional_mut("note")? {
    ///     *note = "ring the bell".into();
    /// }
    /// assert_eq!(order.get_required("note")?.as_str(), Some("ring the bell"));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    #[doc(alias = "get_mut")]
    pub fn get_optional_mut(&mut self, key: &str) -> Result<Option<&mut Value>, ShapeError> {
        self.object_mut()?.get_optional_mut(key)
    }

    /// Returns the value of the last member with the key, or `None` if there isn't one. The value you call it on has to
    /// be an object.
    ///
    /// It skips the others silently, as `JSON.parse` of ECMAScript does. If you want an error for a duplicate key, use
    /// [`get_optional`](Value::get_optional).
    ///
    /// ```
    /// use jstrict::{Value, json};
    ///
    /// let person = r#"{"name": "Ada", "name": "Grace"}"#.parse::<Value>()?;
    /// assert_eq!(person.get_last("name")?, Some(&json!("Grace")));
    /// assert_eq!(person.get_last("born")?, None);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind).
    pub fn get_last(&self, key: &str) -> Result<Option<&Value>, ShapeError> {
        Ok(self.object()?.get_last(key))
    }

    /// Same as [`get_last`](Value::get_last), but lets you change the value.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut response = json!({"data": [1, 2], "more": true});
    /// let data = response.get_last_mut("data")?.map(|data| data.take());
    /// assert_eq!(data, Some(json!([1, 2])));
    /// assert_eq!(response, json!({"data": null, "more": true}));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind).
    pub fn get_last_mut(&mut self, key: &str) -> Result<Option<&mut Value>, ShapeError> {
        Ok(self.object_mut()?.get_last_mut(key))
    }

    /// Iterates over the values of all members with the key, in order. The value you call it on has to be an object.
    ///
    /// ```
    /// use jstrict::Value;
    ///
    /// let headers = r#"{"cookie": "a=1", "host": "x", "cookie": "b=2"}"#.parse::<Value>()?;
    /// let cookies: Vec<&str> = headers
    ///     .get_all("cookie")?
    ///     .filter_map(Value::as_str)
    ///     .collect();
    /// assert_eq!(cookies, ["a=1", "b=2"]);
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`WrongKind`](crate::ShapeErrorKind::WrongKind).
    pub fn get_all(&self, key: &str) -> Result<ObjectGetAll<'_>, ShapeError> {
        Ok(self.object()?.get_all(key))
    }

    /// The object, or the error that the value isn't one.
    fn object(&self) -> Result<&Object, ShapeError> {
        self.as_object().ok_or_else(|| ShapeError::wrong_kind(Kind::Object, self.kind(), None))
    }

    /// The object to change, or the error that the value isn't one.
    fn object_mut(&mut self) -> Result<&mut Object, ShapeError> {
        let found = self.kind();
        self.as_object_mut().ok_or_else(|| ShapeError::wrong_kind(Kind::Object, found, None))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        kind::Kind,
        shape_error::{ShapeError, ShapeErrorKind},
        value::{Object, Value},
    };

    #[test]
    fn a_lookup_in_another_kind_names_both_kinds() {
        let value = Value::from(true);
        for error in [value.get_optional("a").err(), value.get_last("a").err(), value.get_all("a").err()] {
            assert_eq!(error.as_ref().map(ShapeError::kind), Some(ShapeErrorKind::WrongKind));
            assert_eq!(error.as_ref().and_then(ShapeError::expected), Some(Kind::Object));
            assert_eq!(error.as_ref().and_then(ShapeError::found), Some(Kind::Bool));
        }
    }

    #[test]
    fn the_last_one_and_all_of_them_come_with_a_duplicate_key() -> Result<(), ShapeError> {
        let mut object = Object::new();
        object.push("a", 1);
        object.push("b", 2);
        object.push("a", 3);
        let value = Value::from(object);
        assert_eq!(value.get_last("a")?, Some(&Value::from(3)));
        assert_eq!(value.get_last("c")?, None);
        assert!(value.get_all("a")?.eq([&Value::from(1), &Value::from(3)]));
        assert!(value.get_all("c")?.next().is_none());
        Ok(())
    }

    #[test]
    fn a_required_key_is_there_once() {
        let mut object = Object::new();
        object.push("a", 1);
        object.push("b", 2);
        object.push("b", 3);
        let value = Value::from(object);
        assert!(value.get_required("a").is_ok());
        assert_eq!(value.get_required("b").map_err(|error| error.kind()).err(), Some(ShapeErrorKind::DuplicateKey));
        assert_eq!(value.get_required("c").map_err(|error| error.kind()).err(), Some(ShapeErrorKind::MissingKey));
        assert!(matches!(value.get_optional("c"), Ok(None)));
    }

    #[test]
    fn a_nested_value_changes_in_place_or_says_why_not() -> Result<(), ShapeError> {
        let inner: Object = [("port", 80)].into_iter().collect();
        let mut value = Value::from([("server", inner)].into_iter().collect::<Object>());
        *value.get_required_mut("server")?.get_required_mut("port")? = "http".into();
        assert_eq!(value.get_required("server")?.get_required("port")?.as_str(), Some("http"));
        assert!(value.get_optional_mut("client")?.is_none());
        let error = value.get_required_mut("server")?.get_required_mut("port")?.get_required_mut("x").err();
        assert_eq!(error.map(|error| error.kind()), Some(ShapeErrorKind::WrongKind));
        Ok(())
    }
}
