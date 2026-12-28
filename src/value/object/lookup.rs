//! Members by key.

use crate::{
    shape_error::ShapeError,
    value::{Matches, Object, ObjectGetAll, Value},
};

impl Object {
    /// Whether at least one member has the key.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut person = Object::new();
    /// person.insert("name", "Ada");
    /// assert!(person.contains_key("name"));
    /// assert!(!person.contains_key("Name"));
    /// ```
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.members.first(key).is_some()
    }

    /// Returns the value of the only member with the key. It's an error if there isn't one.
    ///
    /// You get the value itself, to compare or copy it. To read it into a Rust type, use
    /// [`read_required`](Object::read_required).
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let person = Object::from([("name", "Ada"), ("city", "London")]);
    /// assert_eq!(person.get_required("name")?, &json!("Ada"));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`MissingKey`](crate::ShapeErrorKind::MissingKey) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required(&self, key: &str) -> Result<&Value, ShapeError> {
        self.get_optional(key)?.ok_or_else(|| ShapeError::missing_key(key, None))
    }

    /// Same as [`get_required`](Object::get_required), but lets you change the value.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut order = Object::new();
    /// order.push("total", 10);
    /// *order.get_required_mut("total")? = 12.into();
    /// assert_eq!(order.to_string(), r#"{"total":12}"#);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`MissingKey`](crate::ShapeErrorKind::MissingKey) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey).
    pub fn get_required_mut(&mut self, key: &str) -> Result<&mut Value, ShapeError> {
        self.get_optional_mut(key)?.ok_or_else(|| ShapeError::missing_key(key, None))
    }

    /// Returns the value of the only member with the key, or `None` if there isn't one.
    ///
    /// A member with the value `null` exists, so you get `Some` for it. [`read_optional`](Object::read_optional) treats
    /// `null` like a missing member, and reads into a Rust type.
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut person = Object::new();
    /// person.push("name", "Ada");
    /// assert_eq!(person.get_optional("name")?, Some(&json!("Ada")));
    /// assert_eq!(person.get_optional("born")?, None);
    ///
    /// person.push("name", "Grace");
    /// assert!(person.get_optional("name").is_err());
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey) if several members have the key.
    #[doc(alias = "get")]
    pub fn get_optional(&self, key: &str) -> Result<Option<&Value>, ShapeError> {
        match self.matches(key) {
            Matches::None => Ok(None),
            Matches::One(value) => Ok(Some(value)),
            Matches::Several => Err(ShapeError::duplicate_key(key, None, None)),
        }
    }

    /// Same as [`get_optional`](Object::get_optional), but lets you change the value.
    ///
    /// A member with the value `null` exists, so you get `Some` for it.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut order = Object::new();
    /// order.push("total", 10);
    /// if let Some(total) = order.get_optional_mut("total")? {
    ///     *total = 12.into();
    /// }
    /// assert_eq!(order.to_string(), r#"{"total":12}"#);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey) if several members have the key.
    #[doc(alias = "get_mut")]
    pub fn get_optional_mut(&mut self, key: &str) -> Result<Option<&mut Value>, ShapeError> {
        self.get_optional(key)?;
        Ok(self.get_last_mut(key))
    }

    /// Returns the value of the last member with the key, or `None` if there isn't one.
    ///
    /// It skips the others silently, as `JSON.parse` of ECMAScript does. If you want an error for a duplicate key, use
    /// [`get_optional`](Object::get_optional).
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut person = Object::new();
    /// person.push("name", "Ada");
    /// person.push("name", "Grace");
    /// assert_eq!(person.get_last("name"), Some(&json!("Grace")));
    /// ```
    #[must_use]
    pub fn get_last(&self, key: &str) -> Option<&Value> {
        self.members.as_slice().get(self.members.last(key)?).map(|member| &member.value)
    }

    /// Same as [`get_last`](Object::get_last), but lets you change the value.
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut order = Object::new();
    /// order.push("tags", json!(["new"]));
    /// if let Some(tags) = order
    ///     .get_last_mut("tags")
    ///     .and_then(|tags| tags.as_array_mut())
    /// {
    ///     tags.push("paid");
    /// }
    /// assert_eq!(order.to_string(), r#"{"tags":["new","paid"]}"#);
    /// ```
    #[must_use]
    pub fn get_last_mut(&mut self, key: &str) -> Option<&mut Value> {
        let last = self.members.last(key)?;
        self.members.as_mut_slice().get_mut(last).map(|member| &mut member.value)
    }

    /// Iterates over the values of all members with the key, in order.
    ///
    /// ```
    /// use jstrict::{Object, Value};
    ///
    /// let mut headers = Object::new();
    /// headers.push("cookie", "a=1");
    /// headers.push("cookie", "b=2");
    /// let cookies: Vec<&str> = headers
    ///     .get_all("cookie")
    ///     .filter_map(Value::as_str)
    ///     .collect();
    /// assert_eq!(cookies, ["a=1", "b=2"]);
    /// ```
    #[must_use]
    pub fn get_all(&self, key: &str) -> ObjectGetAll<'_> {
        ObjectGetAll::new(&self.members, key)
    }

    /// The members with the key.
    pub(crate) fn matches(&self, key: &str) -> Matches<&Value> {
        self.members.matches(key)
    }

    /// The index of the first member with the key.
    pub(crate) fn first_position(&self, key: &str) -> Option<usize> {
        self.members.first(key)
    }

    /// The index of the last member with the key.
    pub(crate) fn last_position(&self, key: &str) -> Option<usize> {
        self.members.last(key)
    }

    /// The index of the next member with the same key as the one at `after`.
    pub(crate) fn following_position(&self, after: usize) -> Option<usize> {
        self.members.following(after)
    }

    /// The value of the member at `position`.
    pub(crate) fn value_at_mut(&mut self, position: usize) -> Option<&mut Value> {
        self.members.as_mut_slice().get_mut(position).map(|member| &mut member.value)
    }
}
