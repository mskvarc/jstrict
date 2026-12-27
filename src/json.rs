//! The macro that builds a value from a literal.

/// Builds a [`Value`](crate::Value) from a JSON literal with Rust values in it.
///
/// - Write `null`, booleans, strings, numbers, arrays and objects as in JSON. A trailing comma is fine. A number with a
///   point or an exponent keeps its text, so `1.50` stays `1.50`.
/// - A value can be any Rust expression that `Value` has a `From` for: a string, an integer, a `bool`, an
///   [`Array`](crate::Array), a `Vec` of these, an [`Object`](crate::Object), another `Value`, or a part of a
///   [`Document`](crate::Document). Put parentheses around a block, because braces mean an object. In a function that
///   takes `impl Into<Value>`, convert first: `let value: Value = value.into();`.
/// - It can also be an `Option` of any of these, where `None` becomes `null`. A reference to a `Vec` or a slice becomes
///   an array with copies of the items, as in `&tags`. For a type of your own, that needs a `From` for a reference to
///   it.
/// - A variable is moved, just as in a function call, so write `&name` if you still need it. Whatever is behind a
///   reference is copied, and that also works for two of them, such as the `&&str` you get from an iterator.
/// - A float can be NaN, which JSON doesn't have, so it goes through `Value::try_from(float)?`. For an `Option`, use
///   `option.map(Value::try_from).transpose()?`.
/// - A key is a string literal, a variable, `&name`, or any other expression in parentheses. If you write a key twice,
///   the object has it twice.
/// - A literal can be as long as you like if each value in it is a literal, a name, an array or an object. If it has
///   other expressions or negative numbers, the limit is about 120 per list. For longer ones, set `#![recursion_limit]`
///   or use [`push`](crate::Array::push).
///
/// ```
/// use jstrict::{NonFinite, Value, json};
///
/// let (id, key, temperature) = (7, "unit", 21.5);
/// let (name, note) = ("north".to_owned(), None::<String>);
/// let tags = vec!["indoor".to_owned(), "roof".to_owned()];
/// let sensor = json!({
///     "id": id,
///     "name": &name,
///     "note": &note,
///     key: "K",
///     ("x-".to_owned() + key): null,
///     "scale": 1.50,
///     "temperature": Value::try_from(temperature)?,
///     "range": [-40, 85],
///     "tags": &tags,
/// });
/// assert_eq!(
///     sensor.to_string(),
///     r#"{"id":7,"name":"north","note":null,"unit":"K","x-unit":null,"scale":1.50,"temperature":21.5,"range":[-40,85],"tags":["indoor","roof"]}"#
/// );
/// # Ok::<(), NonFinite>(())
/// ```
#[macro_export]
macro_rules! json {
    ($($json:tt)+) => {
        $crate::__json!($($json)+)
    };
}

/// Does the work of [`json!`](crate::json), whose docs would otherwise show every arm here.
///
/// What it expands to is in [`__private`](crate::__private). It's exported because `json!` names it in the caller's
/// crate. It isn't part of the API.
#[doc(hidden)]
#[macro_export]
macro_rules! __json {
    // Every member but the last few takes one step of recursion, and the compiler allows 128. A value that is a single
    // token tree needs none, so an object or an array of such values can be as long as you like.
    (@members $object:ident) => {};
    (@members $object:ident $($key:tt : $value:tt),+ $(,)?) => {
        $($object.push($crate::__json!(@key $key), $crate::__json!($value));)+
    };
    (@members $object:ident $key:tt : $value:tt, $($rest:tt)+) => {
        $object.push($crate::__json!(@key $key), $crate::__json!($value));
        $crate::__json!(@members $object $($rest)+);
    };
    (@members $object:ident $key:tt : - $value:literal $(, $($rest:tt)*)?) => {
        $object.push($crate::__json!(@key $key), $crate::__json!(- $value));
        $crate::__json!(@members $object $($($rest)*)?);
    };
    (@members $object:ident $key:tt : $value:expr $(, $($rest:tt)*)?) => {
        $object.push($crate::__json!(@key $key), $crate::__private::value($value));
        $crate::__json!(@members $object $($($rest)*)?);
    };
    // The rest is passed on exactly as the caller wrote it, including the colon, so that an error points there.
    (@members $object:ident & $key:ident $($rest:tt)+) => { $crate::__json!(@members $object (&$key) $($rest)+); };
    (@members $object:ident $key:tt : $wrong:tt $($rest:tt)*) => { $crate::__json!(@wrong [$wrong] $wrong $($rest)*) };
    (@members $object:ident $wrong:tt $($rest:tt)*) => { $crate::__json!(@wrong_key [$wrong] $wrong $($rest)*) };
    (@key ($key:expr)) => { $key };
    (@key $key:expr) => { $key };
    (@items $array:ident) => {};
    (@items $array:ident $($value:tt),+ $(,)?) => {
        $($array.push($crate::__json!($value));)+
    };
    (@items $array:ident $value:tt, $($rest:tt)+) => {
        $array.push($crate::__json!($value));
        $crate::__json!(@items $array $($rest)+);
    };
    (@items $array:ident - $value:literal $(, $($rest:tt)*)?) => {
        $array.push($crate::__json!(- $value));
        $crate::__json!(@items $array $($($rest)*)?);
    };
    (@items $array:ident $value:expr $(, $($rest:tt)*)?) => {
        $array.push($crate::__private::value($value));
        $crate::__json!(@items $array $($($rest)*)?);
    };
    (@items $array:ident $wrong:tt $($rest:tt)*) => { $crate::__json!(@wrong [$wrong] $wrong $($rest)*) };
    // No arm above matches what comes after this mark, so neither of these does. The compiler points at the first token
    // that doesn't fit, which would otherwise be the one after a comma that stands where a value should be.
    (@wrong [,] $comma:tt $($rest:tt)*) => { $crate::__json!($comma) };
    (@wrong [$first:tt] $value:expr $(, $($rest:tt)*)?) => {};
    (@wrong_key [,] $comma:tt $($rest:tt)*) => { $crate::__json!($comma) };
    (@wrong_key [$first:tt] $key:tt : $value:tt $($rest:tt)*) => {};
    (@literal $value:expr, $text:expr) => {
        $crate::__private::value({
            use $crate::__private::OtherLiteral as _;
            $crate::__private::Literal($value).into_json_literal($text)
        })
    };
    (null) => { $crate::Value::Null };
    ([$($items:tt)*]) => {{
        let mut json_array = $crate::__private::array();
        $crate::__json!(@items json_array $($items)*);
        $crate::Value::Array(json_array)
    }};
    ({$($members:tt)*}) => {{
        let mut json_object = $crate::__private::object();
        $crate::__json!(@members json_object $($members)*);
        $crate::Value::Object(json_object)
    }};
    (- $value:literal) => { $crate::__json!(@literal -$value, ::core::concat!("-", ::core::stringify!($value))) };
    (- $($rest:tt)+) => { $crate::__private::value(- $($rest)+) };
    ($value:literal) => { $crate::__json!(@literal $value, ::core::stringify!($value)) };
    ($value:expr) => { $crate::__private::value($value) };
}
