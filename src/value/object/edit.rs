//! The methods that change the members of an object.

use crate::{
    shape_error::ShapeError,
    value::{Object, Str, Value},
};

impl Object {
    /// Sets the value of a key, and returns the value that [`get_last`](Object::get_last) returned before.
    ///
    /// Afterwards, exactly one member has the key. It's where the first one was, or at the end if the key is new. If
    /// the key was a duplicate, all its other members are dropped, and you only get the last value back. To add a
    /// member without dropping any, use [`push`](Object::push).
    ///
    /// This takes constant time on average, unless the key is a duplicate. In that case the later members move forward,
    /// which is a pass over the object. So if you merge into an object with many duplicate keys, each of them costs a
    /// pass.
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut order = Object::new();
    /// order.insert("id", 7);
    /// order.insert("status", "open");
    /// assert_eq!(order.insert("id", 8), Some(json!(7)));
    /// assert_eq!(order.to_string(), r#"{"id":8,"status":"open"}"#);
    /// ```
    ///
    /// This merges two objects. The second one wins, and the order of the first one stays:
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut defaults: Object = [("host", "localhost"), ("log", "warn")]
    ///     .into_iter()
    ///     .collect();
    /// let config: Object = [("log", "debug"), ("user", "ada")].into_iter().collect();
    /// for (key, value) in config {
    ///     defaults.insert(key, value);
    /// }
    /// assert_eq!(
    ///     defaults.to_string(),
    ///     r#"{"host":"localhost","log":"debug","user":"ada"}"#
    /// );
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the object already has `u32::MAX` members and the key is new.
    #[doc(alias = "extend")]
    pub fn insert(&mut self, key: impl Into<Str>, value: impl Into<Value>) -> Option<Value> {
        self.members.set(key.into(), value.into())
    }

    /// Appends a member, even if the object already has the key.
    ///
    /// To replace the value of a key, use [`insert`](Object::insert).
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut headers = Object::new();
    /// headers.push("cookie", "a=1");
    /// headers.push("cookie", "b=2");
    /// assert_eq!(headers.to_string(), r#"{"cookie":"a=1","cookie":"b=2"}"#);
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the object already has `u32::MAX` members.
    pub fn push(&mut self, key: impl Into<Str>, value: impl Into<Value>) {
        self.members.push(key.into(), value.into());
    }

    /// Inserts a member at `index` and moves the later ones back, even if the object already has the key.
    ///
    /// This takes a pass over the object, unless `index` is its end.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut entity = Object::new();
    /// entity.push("type", "Sensor");
    /// entity.insert_at(0, "id", "urn:example:7");
    /// assert_eq!(entity.keys().next(), Some("id"));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if `index` is greater than the number of members, or if the object already has `u32::MAX` members.
    pub fn insert_at(&mut self, index: usize, key: impl Into<Str>, value: impl Into<Value>) {
        self.members.insert_at(index, key.into(), value.into());
    }

    /// Removes the only member with the key and returns its value. It's an error if there isn't one.
    ///
    /// The other members keep their order. The later ones move forward, so this takes a pass over the object, unless
    /// the member is the last one.
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut order = Object::from([("id", 7), ("total", 12)]);
    /// assert_eq!(order.remove_required("id")?, json!(7));
    /// assert_eq!(order.to_string(), r#"{"total":12}"#);
    /// assert!(order.remove_required("id").is_err());
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`MissingKey`](crate::ShapeErrorKind::MissingKey) or [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey). The
    /// object doesn't change in either case.
    pub fn remove_required(&mut self, key: &str) -> Result<Value, ShapeError> {
        self.remove_optional(key)?.ok_or_else(|| ShapeError::missing_key(key, None))
    }

    /// Removes the only member with the key and returns its value, or `None` if there isn't one.
    ///
    /// The other members keep their order. The later ones move forward, so this takes a pass over the object, unless
    /// the member is the last one. It's useful for finding members you don't know: remove the ones you do, and look at
    /// the rest.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut unit = Object::from([("name", "degree"), ("note", "ours")]);
    /// let name = unit
    ///     .remove_optional("name")?
    ///     .map(String::try_from)
    ///     .transpose()?;
    /// assert_eq!(name.as_deref(), Some("degree"));
    /// assert_eq!(unit.to_string(), r#"{"note":"ours"}"#);
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`DuplicateKey`](crate::ShapeErrorKind::DuplicateKey) if several members have the key. The object doesn't change
    /// in that case.
    #[doc(alias = "remove")]
    pub fn remove_optional(&mut self, key: &str) -> Result<Option<Value>, ShapeError> {
        self.get_optional(key)?;
        Ok(self.members.remove(key))
    }

    /// Removes every member with the key and returns the value of the last one, or `None` if there isn't one.
    ///
    /// That's the value that [`get_last`](Object::get_last) returned before. The earlier ones are dropped, so read them
    /// with [`get_all`](Object::get_all) first if you need them. The other members keep their order.
    ///
    /// The later members move forward, so this takes a pass over the object, unless it only removes the last member. To
    /// remove many keys in a single pass, use [`retain`](Object::retain).
    ///
    /// ```
    /// use jstrict::{Object, json};
    ///
    /// let mut order = Object::new();
    /// order.push("id", 7);
    /// order.push("draft", true);
    /// assert_eq!(order.remove_all("draft"), Some(json!(true)));
    /// assert_eq!(order.remove_all("draft"), None);
    /// assert_eq!(order.len(), 1);
    /// ```
    pub fn remove_all(&mut self, key: &str) -> Option<Value> {
        self.members.remove(key)
    }

    /// Renames the key of every member that has the key `from` to `to`, and returns how many there were. The members
    /// stay where they are.
    ///
    /// If a member already has the key `to`, it stays, and the key is a duplicate afterwards. Remove that member first
    /// if you don't want it.
    ///
    /// The time this takes depends on the members with either key and not on the others.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut person = Object::new();
    /// person.push("born", 1815);
    /// person.push("name", "Ada");
    /// assert_eq!(person.rename_key("born", "birthYear"), 1);
    /// assert_eq!(person.to_string(), r#"{"birthYear":1815,"name":"Ada"}"#);
    /// ```
    pub fn rename_key(&mut self, from: &str, to: impl Into<Str>) -> usize {
        self.members.rename(from, &to.into())
    }

    /// Returns the value of the last member with the key so that you can change it. If there isn't one, this appends a
    /// member with the value that `make` returns.
    ///
    /// ```
    /// use jstrict::{Array, Object};
    ///
    /// let mut groups = Object::new();
    /// for (city, person) in [("London", "Ada"), ("Paris", "Marie"), ("London", "Alan")] {
    ///     if let Some(people) = groups
    ///         .get_last_or_insert_with(city, Array::new)
    ///         .as_array_mut()
    ///     {
    ///         people.push(person);
    ///     }
    /// }
    /// assert_eq!(
    ///     groups.to_string(),
    ///     r#"{"London":["Ada","Alan"],"Paris":["Marie"]}"#
    /// );
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the object already has `u32::MAX` members and the key is new.
    #[doc(alias = "entry")]
    #[doc(alias = "get_or_insert_with")]
    pub fn get_last_or_insert_with<V: Into<Value>>(&mut self, key: impl Into<Str>, make: impl FnOnce() -> V) -> &mut Value {
        let key = key.into();
        let index = self.members.last(&key).unwrap_or_else(|| {
            self.push(key, make());
            self.len() - 1
        });
        #[expect(clippy::indexing_slicing, reason = "`index` was found among the members or is that of the last one")]
        let member = &mut self.members.as_mut_slice()[index];
        &mut member.value
    }

    /// Keeps the members for which `keep` returns true, in order, and drops the rest.
    ///
    /// ```
    /// use jstrict::{Object, Value};
    ///
    /// let mut person = Object::new();
    /// person.push("name", "Ada");
    /// person.push("died", Value::Null);
    /// person.retain(|_, value| !value.is_null());
    /// assert_eq!(person.to_string(), r#"{"name":"Ada"}"#);
    /// ```
    pub fn retain(&mut self, keep: impl FnMut(&str, &mut Value) -> bool) {
        self.members.retain(keep);
    }

    /// Drops all members.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point: Object = [("x", 1), ("y", 2)].into_iter().collect();
    /// point.clear();
    /// assert!(point.is_empty());
    /// ```
    pub fn clear(&mut self) {
        self.members.clear();
    }

    /// Sorts the members by the code points of their keys.
    ///
    /// Members with the same key keep their order. Objects inside this one don't change. [Canonical
    /// output](crate::canonical) orders characters past U+FFFF differently, because RFC 8785 section 3.2.3 compares
    /// UTF-16 code units.
    ///
    /// ```
    /// use jstrict::Object;
    ///
    /// let mut point: Object = [("y", 2), ("x", 1)].into_iter().collect();
    /// point.sort_keys();
    /// assert_eq!(point.to_string(), r#"{"x":1,"y":2}"#);
    /// ```
    pub fn sort_keys(&mut self) {
        self.members.sort();
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        shape_error::{ShapeError, ShapeErrorKind},
        value::{Object, Value},
    };
    use alloc::{string::String, vec::Vec};

    /// An object with these members.
    fn object(members: &[(&str, &str)]) -> Object {
        members.iter().copied().collect()
    }

    /// The members of an object whose values are strings.
    fn members(object: &Object) -> Vec<(&str, &str)> {
        object.iter().filter_map(|(key, value)| Some((key, value.as_str()?))).collect()
    }

    /// The string that a call returned.
    fn text(value: Option<Value>) -> Option<String> {
        String::try_from(value?).ok()
    }

    #[test]
    fn insert_leaves_one_member_at_the_first_position_and_returns_the_last_value() {
        let mut object = object(&[("a", "1"), ("b", "2"), ("a", "3"), ("a", "4")]);
        assert_eq!(text(object.insert("a", "5")).as_deref(), Some("4"));
        assert_eq!(members(&object), [("a", "5"), ("b", "2")]);
        assert_eq!(text(object.insert("b", "6")).as_deref(), Some("2"));
        assert!(object.insert("c", "7").is_none());
        assert_eq!(members(&object), [("a", "5"), ("b", "6"), ("c", "7")]);
    }

    #[test]
    fn remove_all_takes_every_match_and_returns_the_last_value() {
        let mut object = object(&[("a", "1"), ("b", "2"), ("a", "3")]);
        assert_eq!(text(object.remove_all("a")).as_deref(), Some("3"));
        assert!(object.remove_all("a").is_none());
        assert_eq!(members(&object), [("b", "2")]);
    }

    #[test]
    fn the_only_member_is_taken_out_and_a_duplicate_stays() {
        let mut object = object(&[("a", "1"), ("b", "2"), ("a", "3"), ("c", "4")]);
        let kind = |error: ShapeError| error.kind();
        assert_eq!(object.remove_required("a").map_err(kind).err(), Some(ShapeErrorKind::DuplicateKey));
        assert_eq!(object.remove_optional("a").map_err(kind).err(), Some(ShapeErrorKind::DuplicateKey));
        assert_eq!(object.remove_required("d").map_err(kind).err(), Some(ShapeErrorKind::MissingKey));
        assert_eq!(object.len(), 4);
        assert_eq!(text(object.remove_required("b").ok()).as_deref(), Some("2"));
        assert_eq!(object.remove_optional("c").map(text).ok().flatten().as_deref(), Some("4"));
        assert!(matches!(object.remove_optional("c"), Ok(None)));
        assert_eq!(members(&object), [("a", "1"), ("a", "3")]);
    }

    #[test]
    fn push_and_insert_at_keep_duplicates() {
        let mut object = object(&[("a", "1")]);
        object.push("a", "2");
        object.insert_at(1, "a", "3");
        assert_eq!(members(&object), [("a", "1"), ("a", "3"), ("a", "2")]);
    }

    #[test]
    fn rename_key_keeps_the_positions_and_counts() {
        let mut object = object(&[("a", "1"), ("b", "2"), ("a", "3")]);
        assert_eq!(object.rename_key("a", "b"), 2);
        assert_eq!(object.rename_key("a", "c"), 0);
        assert_eq!(members(&object), [("b", "1"), ("b", "2"), ("b", "3")]);
    }

    #[test]
    fn get_last_or_insert_with_makes_a_value_only_for_a_new_key() {
        let mut object = object(&[("a", "1"), ("a", "2")]);
        assert_eq!(object.get_last_or_insert_with("a", || "3").as_str(), Some("2"));
        assert_eq!(object.get_last_or_insert_with("b", || "4").as_str(), Some("4"));
        assert_eq!(members(&object), [("a", "1"), ("a", "2"), ("b", "4")]);
    }

    #[test]
    fn sort_keys_orders_by_code_point_and_keeps_duplicates_in_order() {
        // U+FF5E comes before U+1D11E by code point, and after it by UTF-16 code unit.
        let mut object = object(&[("\u{1D11E}", "1"), ("b", "2"), ("\u{FF5E}", "3"), ("b", "4"), ("a", "5")]);
        object.sort_keys();
        assert_eq!(members(&object), [("a", "5"), ("b", "2"), ("b", "4"), ("\u{FF5E}", "3"), ("\u{1D11E}", "1")]);
    }
}
