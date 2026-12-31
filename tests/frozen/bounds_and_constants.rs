//! What compiles stays compiling: constants, `Copy`, the auto traits, lifetimes that shorten, the arguments that a
//! function takes, and the types that the compiler infers.

use core::panic::{RefUnwindSafe, UnwindSafe};
use jstrict::{
    Array,
    ArrayRef,
    CanonicalError,
    CanonicalErrorKind,
    Document,
    Error,
    ErrorKind,
    Format,
    Formatted,
    InvalidNumber,
    Kind,
    Location,
    Member,
    NonFinite,
    Number,
    NumberBuf,
    Object,
    ObjectRef,
    ParseError,
    ParseErrorKind,
    ParseOptions,
    Quoted,
    RawValue,
    ShapeError,
    ShapeErrorKind,
    Span,
    Str,
    Value,
    ValueRef,
    View,
    canonical,
    iter::{
        ArrayIntoIter,
        ArrayRefIter,
        ObjectGetAll,
        ObjectIntoIter,
        ObjectIter,
        ObjectIterMut,
        ObjectKeys,
        ObjectRefDuplicates,
        ObjectRefGetAll,
        ObjectRefIter,
        ObjectRefKeys,
        ObjectRefMembers,
        ObjectRefValues,
        ObjectValues,
        ValueRefWalk,
    },
    json,
};
#[cfg(feature = "serde")]
use jstrict::{Deserializer, SerializeArray, SerializeObject, Serializer};
use std::{borrow::Cow, sync::Arc};

/// The offsets of a span are read in a constant function.
const fn length(span: Span) -> usize {
    span.range().end - span.start() + (span.end() - span.end())
}

#[test]
fn constants_hold_options_formats_and_empty_containers() {
    const OPTIONS: ParseOptions = ParseOptions::new().max_depth(64).reject_duplicate_keys();
    const TABS: Format = Format::pretty().indent_tabs(1);
    const SPACES: Format = Format::compact().indent_spaces(4);
    const NULL: Kind = Value::Null.kind();
    static ARRAY: Array = Array::new();
    static OBJECT: Object = Object::new();
    assert_ne!(OPTIONS, ParseOptions::new());
    assert_ne!(TABS, SPACES);
    assert_eq!(NULL, Kind::Null);
    assert!(ARRAY.is_empty() && OBJECT.is_empty());
    let read: fn(Span) -> usize = length;
    assert_eq!(Document::parse(" [12]").unwrap().root().span().map(read), Some(4));
}

/// A reference to a constant with interior mutability does not compile.
#[test]
fn constants_hold_references_to_empty_containers_options_and_formats() {
    const ARRAY: &Array = &Array::new();
    const OBJECT: &Object = &Object::new();
    const NULL: &Value = &Value::Null;
    const OPTIONS: &ParseOptions = &ParseOptions::new();
    const FORMAT: &Format = &Format::compact();
    assert!(ARRAY.is_empty() && OBJECT.is_empty() && NULL.is_null());
    assert_eq!((OPTIONS, FORMAT), (&ParseOptions::default(), &Format::compact()));
}

/// Compiles for a type with the five auto traits.
fn is_shared_and_moved_freely<T: ?Sized + Send + Sync + Unpin + UnwindSafe + RefUnwindSafe>() {}

/// Compiles for a type with `Copy`.
fn is_copied<T: Copy>() {}

#[test]
fn every_type_has_the_auto_traits() {
    macro_rules! check {
        ($($name:ty)*) => { $(is_shared_and_moved_freely::<$name>();)* };
    }
    check! {
        Array Document Error ErrorKind Format InvalidNumber Kind Location NonFinite Number NumberBuf Object ParseError ParseErrorKind ParseOptions
        ShapeError ShapeErrorKind Span Str Value CanonicalError CanonicalErrorKind ArrayIntoIter ObjectIntoIter
        ArrayRef<'_> Formatted<'_> Member<'_> ObjectRef<'_> Quoted<'_> ValueRef<'_> View<'_>
        ArrayRefIter<'_> ObjectGetAll<'_> ObjectIter<'_> ObjectIterMut<'_> ObjectKeys<'_> ObjectRefDuplicates<'_> ObjectRefGetAll<'_> ObjectRefIter<'_>
        ObjectRefKeys<'_> ObjectRefMembers<'_> ObjectRefValues<'_> ObjectValues<'_> ValueRefWalk<'_>
    }
    #[cfg(feature = "serde")]
    check!(Serializer SerializeArray SerializeObject Deserializer<'_>);
}

#[test]
fn references_places_and_kinds_are_copied() {
    is_copied::<(ValueRef<'_>, View<'_>, ArrayRef<'_>, ObjectRef<'_>, Member<'_>)>();
    is_copied::<(Span, Location, Kind, ErrorKind, ParseErrorKind, ShapeErrorKind, CanonicalErrorKind)>();
}

/// Each type with a lifetime can stand where a shorter one is asked for.
#[test]
fn a_longer_lifetime_becomes_a_shorter_one() {
    macro_rules! shortens {
        ($($name:ident $function:ident)*) => {$(
            fn $function<'short, 'long: 'short>(long: $name<'long>) -> $name<'short> {
                long
            }
            let _: fn($name<'static>) -> $name<'static> = $function;
        )*};
    }
    shortens! {
        ValueRef value_ref View view ArrayRef array_ref ObjectRef object_ref Member member Formatted formatted Quoted quoted
        ArrayRefIter array_ref_iter ObjectGetAll object_get_all ObjectIter object_iter ObjectIterMut object_iter_mut ObjectKeys object_keys
        ObjectRefDuplicates object_ref_duplicates ObjectRefGetAll object_ref_get_all ObjectRefIter object_ref_iter
        ObjectRefKeys object_ref_keys ObjectRefMembers object_ref_members ObjectRefValues object_ref_values ObjectValues object_values
        ValueRefWalk value_ref_walk
    }
    #[cfg(feature = "serde")]
    shortens!(Deserializer deserializer);
}

#[test]
fn a_match_needs_no_wildcard() {
    /// The name of each variant.
    fn names(value: &Value, view: View<'_>, kind: Kind) -> [&'static str; 3] {
        let value = match value {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        let view = match view {
            View::Null => "null",
            View::Bool(_) => "bool",
            View::Number(_) => "number",
            View::String(_) => "string",
            View::Array(_) => "array",
            View::Object(_) => "object",
        };
        let kind = match kind {
            Kind::Null => "null",
            Kind::Bool => "bool",
            Kind::Number => "number",
            Kind::String => "string",
            Kind::Array => "array",
            Kind::Object => "object",
        };
        [value, view, kind]
    }

    for (value, name) in [
        (Value::Null, "null"),
        (true.into(), "bool"),
        (1.into(), "number"),
        ("".into(), "string"),
        (Array::new().into(), "array"),
        (Object::new().into(), "object"),
    ] {
        assert_eq!(names(&value, ValueRef::from(&value).view(), value.kind()), [name; 3]);
    }
}

#[test]
fn json_is_taken_from_every_type_that_holds_it() {
    /// The kind of what any type holds that can be borrowed as JSON.
    fn kind_of<T>(json: &T) -> Kind
    where
        for<'a> &'a T: Into<ValueRef<'a>>,
    {
        json.into().kind()
    }
    let (value, document) = (json!([1]), Document::parse("[1]").unwrap());
    let (array, object) = (Array::from([1]), Object::from([("a", 1)]));
    let reference: &ValueRef<'_> = &document.root();
    for text in [
        canonical::to_string(&value),
        canonical::to_string(&document),
        canonical::to_string(document.root()),
        canonical::to_string(reference),
        canonical::to_string(&array),
        canonical::to_string(ArrayRef::from(&array)),
    ] {
        assert_eq!(text.as_deref(), Ok("[1]"));
    }
    for text in [canonical::to_string(&object), canonical::to_string(ObjectRef::from(&object))] {
        assert_eq!(text.as_deref(), Ok(r#"{"a":1}"#));
    }
    let kinds = [kind_of(&value), kind_of(&document), kind_of(&array), kind_of(reference)];
    assert_eq!((kinds, kind_of(&object)), ([Kind::Array; 4], Kind::Object));
    let text = String::from("[1]");
    for read in [
        Value::parse("[1]"),
        Value::parse(&text),
        Value::parse(text.as_bytes()),
        Value::parse(b"[1]"),
        Value::parse(text.clone()),
        RawValue::parse(&text).and_then(Value::parse),
    ] {
        assert_eq!(read.as_ref(), Ok(&value));
    }
    for read in [
        Document::parse_owned("[1]"),
        Document::parse_owned(text.clone().into_bytes()),
        Document::parse_owned(text),
    ] {
        assert!(read.is_ok_and(|read| read == value));
    }
}

/// The texts live longer than the list in which they stand, and so do the raw values.
fn raw_values<'a>(texts: &[&'a str]) -> Result<Vec<&'a RawValue>, ParseError> {
    texts.iter().map(|text| RawValue::parse(text)).collect()
}

#[test]
fn a_raw_value_is_taken_from_what_becomes_a_str_and_lives_as_long() {
    let (string, cow) = (String::from("[1]"), Cow::from("[1]"));
    let (boxed, shared): (Box<str>, Arc<str>) = ("[1]".into(), "[1]".into());
    for read in [
        RawValue::parse("[1]"),
        RawValue::parse(&string),
        RawValue::parse(&cow),
        RawValue::parse(&boxed),
        RawValue::parse(&shared),
        RawValue::parse_bytes(b"[1]"),
        RawValue::parse_bytes(string.as_bytes()),
        RawValue::parse_bytes(&string.clone().into_bytes()),
    ] {
        assert_eq!(read.map(RawValue::as_str), Ok("[1]"));
    }
    let raw = {
        let texts = vec![string.as_str(), &cow];
        raw_values(&texts)
    };
    assert_eq!(raw.map(|raw| raw.len()), Ok(2));
}

#[test]
fn the_type_of_a_value_is_inferred() {
    fn takes(_: Value) {}
    takes(5.into());
    takes("a".into());
    let text = Value::from("a");
    let list: Vec<Value> = vec![1.into(), "a".into(), (&text).into()];
    let mut array: Array = list.into_iter().collect();
    array.extend([&text]);
    let mut object: Object = [("a", 1)].into_iter().collect();
    object.insert("b", &array);
    object.insert("c", ValueRef::from(&text));
    object.insert("d", Array::new());
    let _ = Array::from(vec![1.into(), "a".into()]);
    let _ = Array::from([1, 2]);
    let _ = Object::from([("a", 1)]);
    assert_eq!((array.len(), object.len()), (4, 4));
    let (id, name) = (7, String::from("roof"));
    let value = json!({"id": id, "name": &name, "part": &array, "same": ValueRef::from(&text), "size": name.len()});
    assert_eq!(value.as_object().map(Object::len), Some(5));
    // An order between a type of the crate and the text of std would leave the type on the right open.
    assert!(name < 's'.into());
    // Nor would `==` between an integer of std and a type of the crate, with the integer on the left.
    assert_eq!(id, "7".parse().unwrap());
}

/// Reads any type that a reference turns into. A `Value` is one, and its conversion cannot fail.
fn read<'a, T, E>(json: ValueRef<'a>) -> Result<T, E>
where
    T: TryFrom<ValueRef<'a>>,
    E: From<T::Error>,
{
    Ok(json.try_into()?)
}

#[test]
fn a_reader_converts_everything_in_the_same_way() -> Result<(), Error> {
    let json = json!("a7");
    let json = ValueRef::from(&json);
    assert_eq!(read::<String, Error>(json)?, "a7");
    assert_eq!(read::<String, ShapeError>(json)?, "a7");
    assert_eq!(read::<Value, Error>(json)?.kind(), Kind::String);
    assert_eq!(read::<Value, ShapeError>(json)?.kind(), Kind::String);
    // The type of a member comes from where it goes, and its text can outlive the reference.
    let order = json!({"id": "a7", "count": 2});
    let (id, count): (&str, u32) = (order.read_required("id")?, order.read_required("count")?);
    assert_eq!((id, count, order.read_optional("note")?.unwrap_or(5)), ("a7", 2, 5));
    Ok(())
}

/// These lines are checked by the compiler. The answers of `==` are frozen elsewhere.
#[test]
fn values_documents_and_references_compare_without_a_conversion() {
    fn compare(value: &Value, document: &Document, reference: ValueRef<'_>) -> [bool; 31] {
        let reference_there = &reference;
        [
            *value == *value,
            *value == value,
            value == *value,
            value == value,
            *value == *document,
            *value == document,
            value == *document,
            value == document,
            *document == *value,
            *document == value,
            document == *value,
            document == value,
            *document == *document,
            *document == document,
            document == *document,
            document == document,
            reference == reference,
            reference == *value,
            reference == value,
            reference == *document,
            reference == document,
            *value == reference,
            value == reference && *document == reference && document == reference,
            reference_there == *value,
            *value == reference_there,
            reference_there == *document,
            *document == reference_there,
            reference_there == reference,
            reference == reference_there,
            reference_there == value,
            document == reference_there,
        ]
    }
    fn containers(array: &Array, items: ArrayRef<'_>, object: &Object, members: ObjectRef<'_>) -> [bool; 4] {
        [*array == items, items == *array, *object == members, members == *object]
    }
    let _: fn(&Value, &Document, ValueRef<'_>) -> [bool; 31] = compare;
    let _: fn(&Array, ArrayRef<'_>, &Object, ObjectRef<'_>) -> [bool; 4] = containers;
}

/// The types that came with 1.1.0 keep the promises of all the others.
#[test]
fn the_types_of_1_1_have_the_auto_traits_and_shorten() {
    use jstrict::{
        RawView,
        Reader,
        Redacted,
        Token,
        iter::{ObjectValuesMut, RawValueItems, RawValueMembers, ValueRefOneOrMany},
    };
    macro_rules! check {
        ($($name:ident $function:ident)*) => {$(
            is_shared_and_moved_freely::<$name<'_>>();
            fn $function<'short, 'long: 'short>(long: $name<'long>) -> $name<'short> {
                long
            }
            let _: fn($name<'static>) -> $name<'static> = $function;
        )*};
    }
    check! {
        Reader reader Token token RawView raw_view Redacted redacted RawValueItems raw_value_items RawValueMembers raw_value_members
        ValueRefOneOrMany value_ref_one_or_many ObjectValuesMut object_values_mut
    }
    #[cfg(feature = "serde")]
    is_shared_and_moved_freely::<(jstrict::Rounded<Value>, jstrict::Rounded<NumberBuf>, jstrict::Rounded<ValueRef<'_>>)>();
}

/// The type that came with 1.2.0 keeps the promises of all the others.
#[test]
fn the_type_of_1_2_has_the_auto_traits_shortens_and_is_copied() {
    use jstrict::NumberParts;
    fn number_parts<'short, 'long: 'short>(long: NumberParts<'long>) -> NumberParts<'short> {
        long
    }
    let _: fn(NumberParts<'static>) -> NumberParts<'static> = number_parts;
    is_shared_and_moved_freely::<NumberParts<'_>>();
    is_copied::<NumberParts<'_>>();
    // The methods take the parts themselves, so each can be passed on as it is.
    let _: fn(NumberParts<'static>) -> bool = NumberParts::has_minus;
    let _: fn(NumberParts<'static>) -> &'static str = NumberParts::integer;
    let _: [fn(NumberParts<'static>) -> Option<&'static str>; 2] = [NumberParts::fraction, NumberParts::exponent];
}
