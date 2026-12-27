//! An [`Object`] does what a list of pairs does, with and without an index over its keys.

use std::collections::BTreeMap;

use jstrict::{Object, ObjectRef, ShapeError, ShapeErrorKind};
use proptest::{
    collection::vec,
    prelude::{Just, Strategy, any, prop_oneof, proptest},
};

use crate::{sequences, text_of, value_of};

/// The model of an object: its members in order.
type Pairs = Vec<(String, String)>;

/// One change to an object. A place counts modulo the number of places there are.
#[derive(Clone, Debug)]
enum Change {
    /// `push`.
    Push(String, String),
    /// `insert`.
    Insert(String, String),
    /// `insert_at`.
    InsertAt(usize, String, String),
    /// `remove_all`.
    RemoveAll(String),
    /// `remove_optional`, and `remove_required` on a copy.
    RemoveOnly(String),
    /// `rename_key`.
    Rename(String, String),
    /// `get_last_or_insert_with`.
    GetOrInsert(String, String),
    /// `retain`, for the keys that are less than this one.
    Retain(String),
    /// `clear`.
    Clear,
    /// `sort_keys`.
    Sort,
    /// An assignment through `get_last_mut`.
    SetLast(String, String),
    /// An assignment through `get_optional_mut` and `get_required_mut`.
    SetOnly(String, String),
    /// An assignment to every value through `iter_mut`, from the back.
    SetAll(String),
    /// `clone`, after which the copy goes on.
    Clone,
    /// `from` an array of pairs, which replaces the object.
    From([(String, String); 3]),
    /// `into_iter` from the back, and `collect`.
    Reverse,
}

/// One of the first `count` keys. They have 1 to 3, 9 and 17 bytes, so that they differ in length and in text.
fn key(count: usize) -> impl Strategy<Value = String> + Clone {
    (0..count).prop_map(|number| format!("{number:0width$}", width = 1 + number % 3 * 8))
}

/// A text for a value.
fn text() -> impl Strategy<Value = String> {
    "[a-e]{0,3}"
}

/// A change that names some of the first `count` keys.
fn change(count: usize) -> impl Strategy<Value = Change> {
    let member = || (key(count), text());
    prop_oneof![
        4 => member().prop_map(|(key, text)| Change::Push(key, text)),
        4 => member().prop_map(|(key, text)| Change::Insert(key, text)),
        4 => (any::<usize>(), key(count), text()).prop_map(|(at, key, text)| Change::InsertAt(at, key, text)),
        2 => key(count).prop_map(Change::RemoveAll),
        3 => key(count).prop_map(Change::RemoveOnly),
        3 => (key(count), key(count)).prop_map(|(from, to)| Change::Rename(from, to)),
        2 => member().prop_map(|(key, text)| Change::GetOrInsert(key, text)),
        1 => key(count).prop_map(Change::Retain),
        1 => Just(Change::Clear),
        1 => Just(Change::Sort),
        1 => member().prop_map(|(key, text)| Change::SetLast(key, text)),
        1 => member().prop_map(|(key, text)| Change::SetOnly(key, text)),
        1 => text().prop_map(Change::SetAll),
        1 => Just(Change::Clone),
        1 => [member(), member(), member()].prop_map(Change::From),
        1 => Just(Change::Reverse),
    ]
}

/// The members to start with and the changes to make. Few keys give many duplicates, and many keys give large objects.
fn sequence() -> impl Strategy<Value = (Pairs, Vec<Change>)> {
    prop_oneof![Just(3_usize), Just(12), Just(150)].prop_flat_map(|count| (vec((key(count), text()), 0..80), vec(change(count), 0..40)))
}

/// The values that the model has for the key, in order.
fn all<'m>(model: &'m Pairs, key: &str) -> Vec<&'m str> {
    model.iter().filter(|(known, _)| known == key).map(|(_, text)| text.as_str()).collect()
}

/// The last value that the model has for the key, to change.
fn last_mut<'m>(model: &'m mut Pairs, key: &str) -> Option<&'m mut String> {
    model.iter_mut().rev().find(|(known, _)| known == key).map(|(_, text)| text)
}

/// Sets the value of the first member with the key, removes the others, and returns the last value. A key without a member
/// gets one at the end.
fn set(model: &mut Pairs, key: String, text: String) -> Option<String> {
    let last = last_mut(model, &key).cloned();
    match model.iter().position(|(known, _)| *known == key) {
        None => model.push((key, text)),
        Some(first) => {
            model[first].1 = text;
            let others = model.split_off(first + 1);
            model.extend(others.into_iter().filter(|(known, _)| *known != key));
        }
    }
    last
}

/// What `get_optional` and `get_required` give for a key with the values `known`.
fn only<'m>(known: &[&'m str]) -> (Result<Option<&'m str>, ShapeErrorKind>, Result<&'m str, ShapeErrorKind>) {
    match *known {
        [] => (Ok(None), Err(ShapeErrorKind::MissingKey)),
        [only] => (Ok(Some(only)), Ok(only)),
        [..] => (Err(ShapeErrorKind::DuplicateKey), Err(ShapeErrorKind::DuplicateKey)),
    }
}

/// Takes the only member with the key out of both. A duplicate key stays in both.
fn remove_only(key: &str, object: &mut Object, model: &mut Pairs) {
    let known = all(model, key);
    let (optional, required) = only(&known);
    let removed = object.clone().remove_required(key);
    assert_eq!(removed.as_ref().map(text_of).map_err(ShapeError::kind), required);
    let removed = object.remove_optional(key);
    assert_eq!(removed.as_ref().map(|value| value.as_ref().map(text_of)).map_err(ShapeError::kind), optional);
    if removed.is_ok() {
        model.retain(|(known, _)| known != key);
    }
}

/// Makes one change to both, and compares what the methods return.
fn apply(change: Change, object: &mut Object, model: &mut Pairs) {
    match change {
        Change::Push(key, text) => {
            object.push(&key, value_of(&text));
            model.push((key, text));
        }
        Change::Insert(key, text) => {
            let known = object.insert(&key, value_of(&text));
            assert_eq!(known.as_ref().map(text_of), set(model, key, text).as_deref());
        }
        Change::InsertAt(at, key, text) => {
            let at = at % (model.len() + 1);
            object.insert_at(at, &key, value_of(&text));
            model.insert(at, (key, text));
        }
        Change::RemoveAll(key) => {
            let known = object.remove_all(&key);
            assert_eq!(known.as_ref().map(text_of), all(model, &key).last().copied());
            model.retain(|(known, _)| *known != key);
        }
        Change::RemoveOnly(key) => remove_only(&key, object, model),
        Change::Rename(from, to) => {
            assert_eq!(object.rename_key(&from, &to), all(model, &from).len());
            for (known, _) in model.iter_mut().filter(|(known, _)| *known == from) {
                known.clone_from(&to);
            }
        }
        Change::GetOrInsert(key, text) => {
            let value = object.get_last_or_insert_with(&key, || value_of(&text));
            if all(model, &key).is_empty() {
                model.push((key.clone(), text.clone()));
            }
            assert_eq!(Some(text_of(&*value)), all(model, &key).last().copied());
        }
        Change::Retain(limit) => {
            object.retain(|key, value| key < limit.as_str() && !value.is_null());
            model.retain(|(key, _)| *key < limit);
        }
        Change::Clear => {
            object.clear();
            model.clear();
        }
        Change::Sort => {
            object.sort_keys();
            model.sort_by(|(left, _), (right, _)| left.cmp(right));
        }
        Change::SetLast(key, text) => match (object.get_last_mut(&key), last_mut(model, &key)) {
            (Some(value), Some(known)) => {
                *value = value_of(&text);
                *known = text;
            }
            (value, known) => assert!(value.is_none() && known.is_none(), "{key} is in one of them"),
        },
        Change::SetOnly(key, text) => {
            let known = all(model, &key);
            let (optional, required) = only(&known);
            assert_eq!(
                object
                    .get_optional_mut(&key)
                    .map(|value| value.map(|value| text_of(&*value)))
                    .map_err(|error| error.kind()),
                optional
            );
            match object.get_required_mut(&key) {
                Ok(value) => {
                    assert_eq!(Ok(text_of(&*value)), required);
                    *value = value_of(&text);
                    set(model, key, text);
                }
                Err(error) => assert_eq!(Err(error.kind()), required),
            }
        }
        Change::SetAll(text) => {
            assert_eq!(object.iter_mut().len(), model.len());
            for ((key, value), (known, old)) in object.iter_mut().rev().zip(model.iter_mut().rev()) {
                assert_eq!((key, text_of(&*value)), (known.as_str(), old.as_str()));
                *value = value_of(&text);
                old.clone_from(&text);
            }
        }
        Change::Clone => *object = object.clone(),
        Change::From(members) => {
            *object = Object::from(members.each_ref().map(|(key, text)| (key, value_of(text))));
            *model = members.into();
        }
        Change::Reverse => {
            *object = object.clone().into_iter().rev().collect();
            model.reverse();
        }
    }
}

/// Reads the object in every way and compares with the model.
fn assert_same(object: &Object, model: &Pairs) {
    let pairs = || model.iter().map(|(key, text)| (key.as_str(), text.as_str()));
    assert!(
        object.iter().map(|(key, value)| (key, text_of(value))).eq(pairs()),
        "{object:?} is not {model:?}"
    );
    assert!(object.iter().rev().map(|(key, value)| (key, text_of(value))).eq(pairs().rev()));
    assert!(object.keys().eq(pairs().map(|(key, _)| key)));
    assert!(object.values().map(text_of).eq(pairs().map(|(_, text)| text)));
    assert_eq!((object.len(), object.is_empty()), (model.len(), model.is_empty()));

    let view = ObjectRef::from(object);
    let (mut by_key, mut repeated) = (BTreeMap::from([("absent", Vec::new())]), Vec::new());
    for (key, text) in pairs() {
        let known: &mut Vec<&str> = by_key.entry(key).or_default();
        if !known.is_empty() {
            repeated.push((key, text));
        }
        known.push(text);
    }
    for (key, known) in by_key {
        assert_eq!(object.contains_key(key), !known.is_empty());
        assert_eq!(object.get_last(key).map(text_of), known.last().copied());
        assert!(object.get_all(key).map(text_of).eq(known.iter().copied()));
        assert!(view.get_all(key).map(text_of).eq(known.iter().copied()));
        let (optional, required) = only(&known);
        assert_eq!(object.get_optional(key).map(|value| value.map(text_of)).map_err(|error| error.kind()), optional);
        assert_eq!(object.get_required(key).map(text_of).map_err(|error| error.kind()), required);
    }
    let duplicates = object.duplicates().map(|member| (member.key(), text_of(member.value())));
    assert_eq!(duplicates.collect::<Vec<_>>(), repeated);
}

proptest! {
    #![proptest_config(sequences())]

    #[test]
    fn an_object_does_what_a_list_of_pairs_does((start, changes) in sequence()) {
        let mut pushed = Object::with_capacity(start.len());
        for (key, text) in &start {
            pushed.push(key, value_of(text));
        }
        assert_same(&pushed, &start);
        let mut object: Object = start.iter().map(|(key, text)| (key, value_of(text))).collect();
        let mut model = start;
        assert_same(&object, &model);
        for change in changes {
            apply(change, &mut object, &mut model);
            assert_same(&object, &model);
        }
    }
}

/// One change of each kind, with keys that the object has once, twice or not at all.
fn every_change() -> Vec<Change> {
    let [once, twice, never, text] = ["0", "000000001", "no", "new"].map(str::to_owned);
    vec![
        Change::Push(twice.clone(), text.clone()),
        Change::Push(never.clone(), text.clone()),
        Change::Insert(once.clone(), text.clone()),
        Change::Insert(twice.clone(), text.clone()),
        Change::Insert(never.clone(), text.clone()),
        Change::InsertAt(0, twice.clone(), text.clone()),
        Change::InsertAt(1, once.clone(), text.clone()),
        Change::RemoveAll(twice.clone()),
        Change::RemoveOnly(once.clone()),
        Change::RemoveOnly(twice.clone()),
        Change::Rename(once.clone(), twice.clone()),
        Change::Rename(twice.clone(), never.clone()),
        Change::GetOrInsert(never, text.clone()),
        Change::Retain(twice.clone()),
        Change::Clear,
        Change::Sort,
        Change::SetLast(twice, text.clone()),
        Change::SetOnly(once, text.clone()),
        Change::SetAll(text),
        Change::Clone,
        Change::Reverse,
    ]
}

/// Makes every sequence of `length` changes to copies of both.
fn apply_every_sequence(changes: &[Change], length: usize, object: &Object, model: &Pairs) {
    if length == 0 {
        return;
    }
    for change in changes {
        let (mut object, mut model) = (object.clone(), model.clone());
        apply(change.clone(), &mut object, &mut model);
        assert_same(&object, &model);
        apply_every_sequence(changes, length - 1, &object, &model);
    }
}

/// An object has an index from 48 members on, so the changes go across that border in both directions.
#[test]
fn every_short_sequence_of_changes_does_what_it_does_to_a_list_of_pairs() {
    let pair = |key: &str| (key.to_owned(), "old".to_owned());
    let changes = every_change();
    let few = if cfg!(debug_assertions) { 3 } else { 4 };
    for (others, length) in [(0, few), (43, few - 1), (44, few - 1), (45, few - 1), (46, few - 1), (60, few - 1)] {
        let mut model = vec![pair("000000001"), pair("0"), pair("000000001")];
        model.extend((0..others).map(|number| pair(&format!("other {number}"))));
        let object: Object = model.iter().map(|(key, text)| (key, value_of(text))).collect();
        apply_every_sequence(&changes, length, &object, &model);
    }
}
