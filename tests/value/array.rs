//! An [`Array`] does what a `Vec` does.

use jstrict::{Array, ArrayRef};
use proptest::{
    collection::vec,
    prelude::{Just, Strategy, any, prop_oneof, proptest},
};

use crate::{sequences, text_of, value_of};

/// One change to an array. A place counts modulo the number of places there are.
#[derive(Clone, Debug)]
enum Change {
    /// `push`.
    Push(String),
    /// `pop`.
    Pop,
    /// `insert`.
    Insert(usize, String),
    /// `remove`.
    Remove(usize),
    /// `swap_remove`.
    SwapRemove(usize),
    /// `truncate`.
    Truncate(usize),
    /// `clear`.
    Clear,
    /// `retain`, for the texts that are less than this one.
    Retain(String),
    /// `extend`.
    Extend(Vec<String>),
    /// `reserve`.
    Reserve(usize),
    /// `sort_by`, which is a method of the slice.
    Sort,
    /// An assignment to an item.
    Set(usize, String),
    /// `clone`, after which the copy goes on.
    Clone,
    /// `into_vec` and `from`.
    ThroughVec,
    /// `from` an array of values, which replaces the array.
    From([String; 3]),
    /// An assignment to every item through `iter_mut`, from the back.
    SetAll(String),
    /// `into_iter` from the back, and `collect`.
    Reverse,
}

/// A text for an item.
fn text() -> impl Strategy<Value = String> {
    "[a-e]{0,3}"
}

/// Any change.
fn change() -> impl Strategy<Value = Change> {
    let place = any::<usize>;
    prop_oneof![
        4 => text().prop_map(Change::Push),
        1 => Just(Change::Pop),
        2 => (place(), text()).prop_map(|(at, text)| Change::Insert(at, text)),
        1 => place().prop_map(Change::Remove),
        1 => place().prop_map(Change::SwapRemove),
        1 => (0_usize..20).prop_map(Change::Truncate),
        1 => Just(Change::Clear),
        1 => text().prop_map(Change::Retain),
        2 => vec(text(), 0..5).prop_map(Change::Extend),
        1 => (0_usize..40).prop_map(Change::Reserve),
        1 => Just(Change::Sort),
        2 => (place(), text()).prop_map(|(at, text)| Change::Set(at, text)),
        1 => Just(Change::Clone),
        1 => Just(Change::ThroughVec),
        1 => [text(), text(), text()].prop_map(Change::From),
        1 => text().prop_map(Change::SetAll),
        1 => Just(Change::Reverse),
    ]
}

/// Makes one change to both, and compares what the methods return.
fn apply(change: Change, array: &mut Array, model: &mut Vec<String>) {
    match change {
        Change::Push(text) => {
            array.push(value_of(&text));
            model.push(text);
        }
        Change::Pop => assert_eq!(array.pop().as_ref().map(text_of), model.pop().as_deref()),
        Change::Insert(at, text) => {
            let at = at % (model.len() + 1);
            array.insert(at, value_of(&text));
            model.insert(at, text);
        }
        Change::Remove(at) if !model.is_empty() => {
            let at = at % model.len();
            assert_eq!(text_of(&array.remove(at)), model.remove(at));
        }
        Change::SwapRemove(at) if !model.is_empty() => {
            let at = at % model.len();
            assert_eq!(text_of(&array.swap_remove(at)), model.swap_remove(at));
        }
        Change::Set(at, text) if !model.is_empty() => {
            let at = at % model.len();
            array[at] = value_of(&text);
            model[at] = text;
        }
        Change::Remove(_) | Change::SwapRemove(_) | Change::Set(..) => {}
        Change::Truncate(len) => {
            array.truncate(len);
            model.truncate(len);
        }
        Change::Clear => {
            array.clear();
            model.clear();
        }
        Change::Retain(limit) => {
            array.retain(|item| text_of(item) < limit.as_str());
            model.retain(|item| *item < limit);
        }
        Change::Extend(texts) => {
            array.extend(texts.iter().map(|text| value_of(text)));
            model.extend(texts);
        }
        Change::Reserve(additional) => array.reserve(additional),
        Change::Sort => {
            array.sort_by(|left, right| text_of(left).cmp(text_of(right)));
            model.sort();
        }
        Change::Clone => *array = array.clone(),
        Change::ThroughVec => *array = Array::from(Vec::from(array.clone())),
        Change::From(texts) => {
            *array = Array::from(texts.each_ref().map(|text| value_of(text)));
            *model = texts.into();
        }
        Change::SetAll(text) => {
            for (item, old) in array.iter_mut().rev().zip(model.iter_mut().rev()) {
                assert_eq!(text_of(&*item), old.as_str());
                *item = value_of(&text);
                old.clone_from(&text);
            }
        }
        Change::Reverse => {
            *array = array.clone().into_iter().rev().collect();
            model.reverse();
        }
    }
}

/// Reads the array in every way and compares with the model.
fn assert_same(array: &Array, model: &[String]) {
    assert!(array.iter().map(text_of).eq(model));
    assert!(array.into_iter().rev().map(text_of).eq(model.iter().rev()));
    assert_eq!((array.len(), array.is_empty()), (model.len(), model.is_empty()));
    assert_eq!(array.first().map(text_of), model.first().map(String::as_str));
    let view = ArrayRef::from(array);
    assert!(view.iter().map(text_of).eq(model));
    assert_eq!((view.len(), view.iter().len()), (model.len(), model.len()));
}

proptest! {
    #![proptest_config(sequences())]

    #[test]
    fn an_array_does_what_a_vec_does(start in vec(text(), 0..10), changes in vec(change(), 0..40)) {
        let mut pushed = Array::with_capacity(start.len());
        for text in &start {
            pushed.push(value_of(text));
        }
        assert_same(&pushed, &start);
        let mut array: Array = start.iter().map(|text| value_of(text)).collect();
        let mut model = start;
        assert_same(&array, &model);
        for change in changes {
            apply(change, &mut array, &mut model);
            assert_same(&array, &model);
        }
    }
}
