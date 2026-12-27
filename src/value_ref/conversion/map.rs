//! Makes a std map from an object.
//!
//! A map has one value per key, so an object that repeats a key doesn't convert into one. [`Object`](crate::Object) is
//! the map that keeps every member, in order. [`Value`] and [`ValueRef`] have impls of their own, because converting
//! into them can't fail.

use crate::{
    shape_error::ShapeError,
    value::Value,
    value_ref::{ObjectRef, ValueRef},
};
use alloc::{collections::BTreeMap, string::String};
use core::convert::identity;
#[cfg(feature = "std")]
use core::hash::BuildHasher;
#[cfg(feature = "std")]
use std::collections::HashMap;

/// Collects the members of the object `value` into a map, with each value as `read` returns it, up to the first one
/// that doesn't fit. If the object repeats a key, this fails before it reads any value.
fn members<'a, K, V, E, M>(value: ValueRef<'a>, read: impl Fn(ValueRef<'a>) -> Result<V, E>) -> Result<M, E>
where
    K: From<&'a str>,
    E: From<ShapeError>,
    M: FromIterator<(K, V)>,
{
    let object = ObjectRef::try_from(value)?;
    if let Some(member) = object.duplicates().next() {
        return Err(object.duplicate_key(member.key()).into());
    }
    object.iter().map(|(key, value)| Ok((key.into(), read(value)?))).collect()
}

/// `TryFrom` a reference and a value for maps to a type `V`. The parameter for the hasher, if a map has one, comes
/// before the map.
macro_rules! maps {
    ($($(#[$documentation:meta])* [$($hasher:ident)?] $map:ty;)*) => {$(
        $(#[$documentation])*
        impl<'a, V $(, $hasher: BuildHasher + Default)?> TryFrom<ValueRef<'a>> for $map
        where
            V: TryFrom<ValueRef<'a>>,
            V::Error: From<ShapeError>,
        {
            type Error = V::Error;

            fn try_from(value: ValueRef<'a>) -> Result<$map, V::Error> {
                members(value, V::try_from)
            }
        }

        /// Same as from a [`ValueRef`].
        impl<'a, V $(, $hasher: BuildHasher + Default)?> TryFrom<&'a Value> for $map
        where
            V: TryFrom<ValueRef<'a>>,
            V::Error: From<ShapeError>,
        {
            type Error = V::Error;

            fn try_from(value: &'a Value) -> Result<$map, V::Error> {
                members(value.into(), V::try_from)
            }
        }
    )*};
}

/// `TryFrom` a reference and a value for maps to JSON of any kind, each with the function that makes a value of the
/// map. The parameter for the hasher, if a map has one, comes before the map.
macro_rules! maps_to_json {
    ($($(#[$documentation:meta])* [$($hasher:ident)?] $map:ty, $read:expr;)*) => {$(
        $(#[$documentation])*
        impl<'a $(, $hasher: BuildHasher + Default)?> TryFrom<ValueRef<'a>> for $map {
            type Error = ShapeError;

            fn try_from(value: ValueRef<'a>) -> Result<$map, ShapeError> {
                members(value, |value| Ok($read(value)))
            }
        }

        /// Same as from a [`ValueRef`].
        impl<'a $(, $hasher: BuildHasher + Default)?> TryFrom<&'a Value> for $map {
            type Error = ShapeError;

            fn try_from(value: &'a Value) -> Result<$map, ShapeError> {
                ValueRef::from(value).try_into()
            }
        }
    )*};
}

maps! {
    /// Reads the members of an object by key, and stops at the first value that doesn't fit.
    ///
    /// A map keeps one value per key, so an object with a duplicate key is an error. It has the locations of the first
    /// two members with that key. If you want to keep them all, use an [`Object`](crate::Object).
    ///
    /// ```
    /// use jstrict::{Document, ShapeErrorKind};
    /// use std::collections::BTreeMap;
    ///
    /// let doc = Document::parse(r#"{"stock": {"pen": 12, "ink": 3}, "sold": {"pen": 1, "pen": 2}}"#)?;
    /// let stock: BTreeMap<String, u32> = doc.read_required("stock")?;
    /// assert_eq!(stock.get("ink"), Some(&3));
    ///
    /// let sold = doc.read_required::<BTreeMap<String, u32>>("sold");
    /// assert_eq!(
    ///     sold.map_err(|error| error.kind()),
    ///     Err(ShapeErrorKind::DuplicateKey)
    /// );
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    [] BTreeMap<String, V>;
    /// Reads the members of an object by key. The keys borrow from the object. Everything else is as with `String`
    /// keys.
    [] BTreeMap<&'a str, V>;
}

#[cfg(feature = "std")]
maps! {
    /// Reads the members of an object by key, and stops at the first value that doesn't fit. As with a [`BTreeMap`], an
    /// object with a duplicate key is an error.
    ///
    /// ```
    /// use jstrict::json;
    /// use std::collections::HashMap;
    ///
    /// let request = json!({"headers": {"accept": "text/html", "host": "example.org"}});
    /// let headers: HashMap<String, String> = request.read_required("headers")?;
    /// assert_eq!(headers.get("host").map(String::as_str), Some("example.org"));
    /// # Ok::<(), jstrict::ShapeError>(())
    /// ```
    [S] HashMap<String, V, S>;
    /// Reads the members of an object by key. The keys borrow from the object. Everything else is as with `String`
    /// keys.
    [S] HashMap<&'a str, V, S>;
}

maps_to_json! {
    /// Copies the members of an object by key. The values can be of any kind. An object with a duplicate key is an
    /// error. If you want to keep every member, use an [`Object`](crate::Object).
    ///
    /// ```
    /// use jstrict::{Document, Value, json};
    /// use std::collections::BTreeMap;
    ///
    /// let doc = Document::parse(r#"{"labels": {"floor": 3, "room": "b"}}"#)?;
    /// let labels: BTreeMap<String, Value> = doc.read_required("labels")?;
    /// assert_eq!(labels.get("floor"), Some(&json!(3)));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    [] BTreeMap<String, Value>, ValueRef::to_value;
    /// Copies the values of an object by key. The values can be of any kind, and the keys borrow from the object.
    [] BTreeMap<&'a str, Value>, ValueRef::to_value;
    /// Returns references to the values of an object by key. The values can be of any kind. An object with a duplicate
    /// key is an error.
    ///
    /// ```
    /// use jstrict::{Document, Kind, ValueRef};
    /// use std::collections::BTreeMap;
    ///
    /// let doc = Document::parse(r#"{"labels": {"floor": 3, "room": "b"}}"#)?;
    /// let labels: BTreeMap<String, ValueRef> = doc.read_required("labels")?;
    /// assert_eq!(labels.get("floor").map(|label| label.kind()), Some(Kind::Number));
    /// # Ok::<(), jstrict::Error>(())
    /// ```
    [] BTreeMap<String, ValueRef<'a>>, identity;
    /// Returns references to the values of an object by key. The values can be of any kind, and the keys borrow from
    /// the object.
    [] BTreeMap<&'a str, ValueRef<'a>>, identity;
}

#[cfg(feature = "std")]
maps_to_json! {
    /// Copies the members of an object by key. The values can be of any kind. As with a [`BTreeMap`], an object with a
    /// duplicate key is an error.
    [S] HashMap<String, Value, S>, ValueRef::to_value;
    /// Copies the values of an object by key. The values can be of any kind, and the keys borrow from the object.
    [S] HashMap<&'a str, Value, S>, ValueRef::to_value;
    /// Returns references to the values of an object by key. The values can be of any kind. As with a [`BTreeMap`], an
    /// object with a duplicate key is an error.
    [S] HashMap<String, ValueRef<'a>, S>, identity;
    /// Returns references to the values of an object by key. The values can be of any kind, and the keys borrow from
    /// the object.
    [S] HashMap<&'a str, ValueRef<'a>, S>, identity;
}

#[cfg(test)]
mod tests {
    use crate::{
        document::Document,
        kind::Kind,
        location::Location,
        shape_error::{ShapeError, ShapeErrorKind},
        value::Value,
        value_ref::ValueRef,
    };
    use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
    #[cfg(feature = "std")]
    use std::collections::HashMap;

    /// The error of a text for each map to a `u8`. It has to be the same for all of them.
    fn error_of(text: &str) -> ShapeError {
        let document = Document::parse(text).unwrap();
        let root = document.root();
        let error = BTreeMap::<String, u8>::try_from(root).unwrap_err();
        assert_eq!(BTreeMap::<&str, u8>::try_from(root), Err(error.clone()));
        #[cfg(feature = "std")]
        assert_eq!(
            (HashMap::<String, u8>::try_from(root), HashMap::<&str, u8>::try_from(root)),
            (Err(error.clone()), Err(error.clone()))
        );
        error
    }

    #[test]
    fn an_object_becomes_a_map_of_its_members() {
        let text = r#"{"b":1,"a":2.0,"\u0063":3}"#;
        let (document, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
        let expected = [("a", 2), ("b", 1), ("c", 3)];
        for json in [document.root(), ValueRef::from(&value)] {
            assert!(BTreeMap::<&str, u8>::try_from(json).unwrap().into_iter().eq(expected));
            let owned: Vec<_> = BTreeMap::<String, u8>::try_from(json).unwrap().into_iter().collect();
            assert_eq!(owned, expected.map(|(key, number)| (key.into(), number)));
            #[cfg(feature = "std")]
            assert_eq!(HashMap::<&str, u8>::try_from(json), Ok(HashMap::from(expected)));
        }
        assert_eq!(BTreeMap::<&str, u8>::try_from(&value), Ok(BTreeMap::from(expected)));
        assert_eq!(BTreeMap::<String, u8>::try_from(&Value::parse("{}").unwrap()), Ok(BTreeMap::new()));
    }

    #[test]
    fn a_duplicate_key_is_no_map_and_the_error_has_both_locations() {
        let error = error_of(r#"{"a":1,"b":2,"\u0061":3,"b":4,"a":"x"}"#);
        assert_eq!((error.kind(), error.key()), (ShapeErrorKind::DuplicateKey, Some("a")));
        assert_eq!(error.first_key_location().map(Location::column), Some(2));
        assert_eq!(error.location().map(Location::column), Some(14));
    }

    #[test]
    fn a_map_to_json_takes_values_of_any_kind_and_no_duplicate_key() {
        let text = r#"{"b":[1.50,{}],"a":null}"#;
        let (document, value) = (Document::parse(text).unwrap(), Value::parse(text).unwrap());
        for json in [document.root(), ValueRef::from(&value)] {
            let map = BTreeMap::<String, Value>::try_from(json).unwrap();
            let members: Vec<_> = map.iter().map(|(key, value)| format!("{key}{value}")).collect();
            assert_eq!(members, ["anull", "b[1.50,{}]"]);
            assert!(BTreeMap::<&str, Value>::try_from(json).unwrap().into_values().eq(map.values().cloned()));
            let references = BTreeMap::<String, ValueRef<'_>>::try_from(json).unwrap();
            assert!(references.keys().eq(map.keys()) && references.values().zip(map.values()).all(|(left, right)| left.is_identical(right)));
            assert!(
                BTreeMap::<&str, ValueRef<'_>>::try_from(json)
                    .unwrap()
                    .into_values()
                    .eq(references.into_values())
            );
            #[cfg(feature = "std")]
            assert_eq!(HashMap::<String, Value>::try_from(json).unwrap(), map.into_iter().collect());
        }
        assert_eq!(BTreeMap::<&str, Value>::try_from(&value).unwrap().len(), 2);
        let twice = Document::parse(r#"{"a":1,"a":1}"#).unwrap();
        assert_eq!(
            BTreeMap::<String, Value>::try_from(twice.root()).unwrap_err().kind(),
            ShapeErrorKind::DuplicateKey
        );
        assert_eq!(BTreeMap::<String, Value>::try_from(&Value::Null).unwrap_err().kind(), ShapeErrorKind::WrongKind);
    }

    #[test]
    fn a_value_that_does_not_fit_and_another_kind_are_errors() {
        let error = error_of(r#"{"a":1,"b":{"c":1},"d":300}"#);
        assert_eq!((error.expected(), error.found()), (Some(Kind::Number), Some(Kind::Object)));
        assert_eq!(error.location().map(Location::column), Some(12));
        let error = error_of(" []");
        assert_eq!((error.expected(), error.found()), (Some(Kind::Object), Some(Kind::Array)));
        assert_eq!(error.location().map(Location::column), Some(2));
    }
}
