//! Changes of values, made at random and compared with a model that is nothing but nested lists.
//!
//! A value shares memory with others: with the rest of the text it was parsed from, with its copies, and with the parts
//! that were taken out of it. So [`run`] keeps a few values at once, moves parts from one to another, copies them, drops
//! them in any order, and changes all of them in every way that the crate has. The model does the same to its own lists,
//! and after each step both have to say the same.

use jstrict::{Array, Document, NumberBuf, Object, Str, Value};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    mem,
};

/// How many values there are at once.
const VALUES: usize = 4;

/// How many members or items a value that is made at random has at most.
const PARTS: usize = 6;

/// Texts of strings and keys: empty, short, as long as a value keeps in place, and longer.
const TEXTS: [&str; 7] = [
    "",
    "a",
    "b",
    "a key of 23 bytes, or so",
    "a text of 24 bytes, yes.",
    "a text that is longer than what a value keeps in place",
    "another text that is longer than what a value keeps in place, and by a good deal more than the first one",
];

/// Numbers, short and long.
const NUMBERS: [&str; 5] = [
    "0",
    "-1.50",
    "1e400",
    "123456789012345678901234",
    "12345678901234567890123456789012345678901234567890.5",
];

/// A value of the model.
#[derive(Clone, Debug, Default, PartialEq)]
enum Plain {
    /// `null`.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// A number, by its text.
    Number(&'static str),
    /// A string.
    String(&'static str),
    /// An array.
    Array(Vec<Plain>),
    /// An object.
    Object(Vec<(&'static str, Plain)>),
}

impl Plain {
    /// Adds the compact text of the value to `text`.
    fn write(&self, text: &mut String) {
        match self {
            Plain::Null => text.push_str("null"),
            Plain::Bool(bool) => text.push_str(if *bool { "true" } else { "false" }),
            Plain::Number(number) => text.push_str(number),
            Plain::String(string) => text.extend(["\"", string, "\""]),
            Plain::Array(items) => {
                text.push('[');
                for (position, item) in items.iter().enumerate() {
                    text.push_str(if position == 0 { "" } else { "," });
                    item.write(text);
                }
                text.push(']');
            }
            Plain::Object(members) => {
                text.push('{');
                for (position, (key, value)) in members.iter().enumerate() {
                    text.push_str(if position == 0 { "" } else { "," });
                    text.extend(["\"", key, "\":"]);
                    value.write(text);
                }
                text.push('}');
            }
        }
    }

    /// Returns the compact text of the value.
    fn text(&self) -> String {
        let mut text = String::new();
        self.write(&mut text);
        text
    }

    /// Returns the same value of the crate, made part by part.
    fn build(&self) -> Value {
        match self {
            Plain::Null => Value::Null,
            Plain::Bool(bool) => (*bool).into(),
            Plain::Number(number) => number.parse::<NumberBuf>().unwrap_or_else(|_| 0.into()).into(),
            Plain::String(string) => (*string).into(),
            Plain::Array(items) => items.iter().map(Plain::build).collect::<Array>().into(),
            Plain::Object(members) => members.iter().map(|(key, value)| (*key, value.build())).collect::<Object>().into(),
        }
    }
}

/// What chooses the changes. Each call gets a number below its argument.
type Choose<'c> = &'c mut dyn FnMut(usize) -> usize;

/// A value of the model with at most `depth` levels.
fn plain(choose: Choose<'_>, depth: usize) -> Plain {
    match choose(if depth == 0 { 4 } else { 8 }) {
        0 => Plain::Null,
        1 => Plain::Bool(choose(2) == 0),
        2 => Plain::Number(NUMBERS[choose(NUMBERS.len())]),
        3 => Plain::String(TEXTS[choose(TEXTS.len())]),
        4 | 5 => Plain::Array((0..choose(PARTS)).map(|_| plain(choose, depth - 1)).collect()),
        _ => Plain::Object((0..choose(PARTS)).map(|_| (TEXTS[choose(TEXTS.len())], plain(choose, depth - 1))).collect()),
    }
}

/// A value and its model.
fn fresh(choose: Choose<'_>) -> (Value, Plain) {
    let mut model = plain(choose, 4);
    if choose(8) == 0 {
        // Now and then one with enough parts for an index, in a block that is large against them.
        let member = |choose: Choose<'_>, number: usize| (TEXTS[number % TEXTS.len()], plain(choose, 1));
        model = Plain::Object((0..60).map(|number| member(choose, number)).chain([("a", model)]).collect());
    }
    let text = model.text();
    let value = match choose(3) {
        0 => model.build(),
        1 => Document::parse(&text).map_or(Value::Null, |document| document.root().to_value()),
        _ => Value::parse(&text).unwrap_or_default(),
    };
    (value, model)
}

/// Goes down from a value to a part of it, by `&mut`, and does `change` to both.
fn at_a_part<T>(choose: Choose<'_>, value: &mut Value, model: &mut Plain, change: impl FnOnce(Choose<'_>, &mut Value, &mut Plain) -> T) -> T {
    let (mut value, mut model) = (value, model);
    while choose(4) != 0 {
        let count = match &*model {
            Plain::Array(items) => items.len(),
            Plain::Object(members) => members.len(),
            Plain::Null | Plain::Bool(_) | Plain::Number(_) | Plain::String(_) => 0,
        };
        if count == 0 {
            break;
        }
        let at = choose(count);
        (value, model) = match (value, model) {
            (Value::Array(array), Plain::Array(items)) => (&mut array[at], &mut items[at]),
            (Value::Object(object), Plain::Object(members)) => (object.iter_mut().nth(at).unwrap().1, &mut members[at].1),
            (value, model) => panic!("{value} and {model:?} are of two kinds"),
        };
    }
    change(choose, value, model)
}

/// Changes an array.
fn change_array(choose: Choose<'_>, array: &mut Array, items: &mut Vec<Plain>, (value, model): (Value, Plain)) {
    let count = items.len();
    match choose(14) {
        0 | 1 => {
            array.push(value);
            items.push(model);
        }
        2 => assert_same(array.pop(), items.pop()),
        3 => {
            let at = choose(count + 1);
            array.insert(at, value);
            items.insert(at, model);
        }
        4 if count > 0 => {
            let at = choose(count);
            assert_same(Some(array.remove(at)), Some(items.remove(at)));
        }
        5 if count > 0 => {
            let at = choose(count);
            assert_same(Some(array.swap_remove(at)), Some(items.swap_remove(at)));
        }
        6 => {
            let length = choose(count + 1);
            array.truncate(length);
            items.truncate(length);
        }
        7 => {
            array.retain(|item| !item.is_null());
            items.retain(|item| *item != Plain::Null);
        }
        8 => {
            array.reverse();
            items.reverse();
        }
        9 => {
            array.reserve(choose(10));
            array.extend([value]);
            items.push(model);
        }
        10 => *array = Array::from(mem::take(array).into_vec()),
        11 => *array = mem::take(array).into_iter().collect(),
        12 => {
            let (copy, last) = (array.clone(), array.last().cloned());
            assert_eq!((copy == *array, last.as_ref()), (true, array.last()));
            *array = copy;
        }
        _ => {
            array.clear();
            items.clear();
        }
    }
}

/// Changes an object.
fn change_object(choose: Choose<'_>, object: &mut Object, members: &mut Vec<(&'static str, Plain)>, (value, model): (Value, Plain)) {
    let key = TEXTS[choose(TEXTS.len())];
    let first = members.iter().position(|(known, _)| *known == key);
    let last = members.iter().rposition(|(known, _)| *known == key);
    assert_eq!(
        (object.contains_key(key), object.get_all(key).count()),
        (first.is_some(), members.iter().filter(|(known, _)| *known == key).count())
    );
    match choose(13) {
        0 | 1 => {
            object.push(key, value);
            members.push((key, model));
        }
        2 | 3 => {
            let before = object.insert(key, value);
            let known = last.map(|last| members[last].1.clone());
            assert_same(before, known);
            if let Some(first) = first {
                let mut position = 0;
                members.retain(|(known, _)| {
                    position += 1;
                    *known != key || position - 1 == first
                });
                members[first].1 = model;
            } else {
                members.push((key, model));
            }
        }
        4 => {
            let at = choose(members.len() + 1);
            object.insert_at(at, key, value);
            members.insert(at, (key, model));
        }
        5 | 6 => {
            let known = last.map(|last| members[last].1.clone());
            assert_same(object.remove_all(key), known);
            members.retain(|(known, _)| *known != key);
        }
        7 => {
            let to = TEXTS[choose(TEXTS.len())];
            object.rename_key(key, to);
            for (known, _) in members.iter_mut().filter(|(known, _)| *known == key) {
                *known = to;
            }
        }
        8 => {
            object.retain(|known, value| known != key || value.is_null());
            members.retain(|(known, value)| *known != key || *value == Plain::Null);
        }
        9 => {
            object.sort_keys();
            members.sort_by_key(|(key, _)| *key);
        }
        10 => {
            let part = object.get_last_or_insert_with(key, || value);
            let taken = part.take();
            let known = if let Some(last) = last {
                mem::take(&mut members[last].1)
            } else {
                members.push((key, Plain::Null));
                model
            };
            assert_same(Some(taken), Some(known));
        }
        11 => *object = mem::take(object).into_iter().collect::<Vec<(Str, Value)>>().into_iter().collect(),
        _ => {
            object.clear();
            members.clear();
        }
    }
}

/// Checks that a value has the text of its model.
fn assert_same(value: Option<Value>, model: Option<Plain>) {
    assert_eq!(value.map(|value| value.to_string()), model.map(|model| model.text()));
}

/// The hash of a value.
fn hash(value: &Value) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

/// Makes `steps` changes that `choose` decides about.
///
/// # Panics
///
/// Panics if a value isn't what the model says.
pub fn run(steps: usize, mut choose: impl FnMut(usize) -> usize) {
    let choose: Choose<'_> = &mut choose;
    let mut values: Vec<(Value, Plain)> = (0..VALUES).map(|_| fresh(choose)).collect();
    for _ in 0..steps {
        let (one, other) = (choose(VALUES), choose(VALUES));
        let (mut value, mut model) = mem::take(&mut values[one]);
        match choose(14) {
            0 => (value, model) = fresh(choose),
            1 => values[other] = (value.clone(), model.clone()),
            // A part of this one goes to another one, in each way that there is.
            2..=4 => {
                let way = choose(4);
                values[other] = at_a_part(choose, &mut value, &mut model, |_, value, model| match way {
                    0 => (value.take(), mem::take(model)),
                    1 => (mem::take(value), mem::take(model)),
                    2 => (value.clone(), model.clone()),
                    _ => (mem::replace(value, true.into()), mem::replace(model, Plain::Bool(true))),
                });
            }
            // Two parts of two values change places.
            5 | 6 if one != other => {
                let (other_value, other_model) = &mut values[other];
                at_a_part(choose, &mut value, &mut model, |choose, value, model| {
                    at_a_part(choose, other_value, other_model, |_, other_value, other_model| {
                        mem::swap(value, other_value);
                        mem::swap(model, other_model);
                    });
                });
            }
            // All parts of this one become values.
            7 => match (mem::take(&mut value), mem::take(&mut model)) {
                (Value::Array(array), Plain::Array(items)) => {
                    for (at, part) in array.into_iter().zip(items).take(VALUES).enumerate() {
                        values[at] = part;
                    }
                }
                (Value::Object(object), Plain::Object(members)) => {
                    let parts = object.into_iter().zip(members);
                    for (at, ((key, value), (known, model))) in parts.rev().take(VALUES).enumerate() {
                        assert_eq!(key, known);
                        values[at] = (value, model);
                    }
                }
                whole => (value, model) = whole,
            },
            8 => {
                let part = fresh(choose);
                at_a_part(choose, &mut value, &mut model, |_, value, model| (*value, *model) = part);
            }
            _ => {
                // Something small, or all of another value.
                let part = if choose(2) == 0 { mem::take(&mut values[other]) } else { fresh(choose) };
                at_a_part(choose, &mut value, &mut model, |choose, value, model| match (value, model) {
                    (Value::Array(array), Plain::Array(items)) => change_array(choose, array, items, part),
                    (Value::Object(object), Plain::Object(members)) => change_object(choose, object, members, part),
                    (value, model) => (*value, *model) = part,
                });
            }
        }
        // Moving everything into one value lets it grow without an end.
        if model.text().len() > 20_000 {
            (value, model) = fresh(choose);
        }
        let text = model.text();
        assert_eq!(value.to_string(), text);
        let again = Value::parse(&text).unwrap_or_default();
        assert!(value == again && value.is_identical(&again) && hash(&value) == hash(&again), "{text}");
        values[one] = (value, model);
        for (value, model) in &values {
            assert_eq!(value.to_string(), model.text());
        }
    }
}
