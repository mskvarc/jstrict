//! The objects that a merge patch reaches into, while it's applied.
//!
//! A member that the patch removes stays in its object with a mark until the end, and then all of them go in one pass.
//! Removing them one by one would take a pass over the object for each.

use crate::value::{Object, Value};
use alloc::{vec, vec::Vec};
use foldhash::fast::RandomState;
use hashbrown::HashMap;

/// All objects that the patch reaches into, outer ones before those in them.
pub(super) struct Opened {
    /// The objects.
    objects: Vec<Patched>,
    /// The number of the object that was taken out of a member, by the number of the object with the member and the
    /// position of the member in it.
    inner: HashMap<(usize, usize), usize, RandomState>,
}

/// An object that's being patched.
struct Patched {
    /// The object.
    object: Object,
    /// Whether the member at each position has to go. A member behind the end of the list stays.
    leaving: Vec<bool>,
    /// The number of the object that this one is in, and the position of its member. It's `None` for the outermost
    /// one, and for an object that the patch has replaced or removed in the meantime.
    place: Option<(usize, usize)>,
}

impl Patched {
    /// Opens what is in `value`. Anything that isn't an object is dropped, and an empty object takes its place, as in
    /// RFC 7396 section 2.
    fn new(value: Value, place: Option<(usize, usize)>) -> Patched {
        let object = match value {
            Value::Object(object) => object,
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => Object::new(),
        };
        Patched {
            object,
            leaving: Vec::new(),
            place,
        }
    }

    /// Whether the member at `position` has to go.
    fn is_leaving(&self, position: usize) -> bool {
        self.leaving.get(position).is_some_and(|&leaving| leaving)
    }

    /// Returns the position of the last member with the key that stays.
    ///
    /// If the last one has to go, so do all the others, because they get their marks together and a new member goes to
    /// the end.
    fn last(&self, key: &str) -> Option<usize> {
        self.object.last_position(key).filter(|&last| !self.is_leaving(last))
    }

    /// Returns the position of the last member with the key, and adds one if none stays.
    fn last_or_new(&mut self, key: &str) -> usize {
        self.last(key).unwrap_or_else(|| {
            self.object.push(key, Value::Null);
            self.object.len() - 1
        })
    }

    /// Marks the members with the key, the last of which is at `last`.
    fn mark(&mut self, key: &str, last: usize) {
        self.leaving.resize(self.object.len(), false);
        // If the first one has a mark, only the last one doesn't. It came after the others had got theirs.
        let first = self.object.first_position(key).filter(|&first| !self.is_leaving(first));
        let mut next = first.or(Some(last));
        while let Some(position) = next {
            if let Some(leaving) = self.leaving.get_mut(position) {
                *leaving = true;
            }
            next = self.object.following_position(position);
        }
    }

    /// Returns the object without the members that have to go.
    fn close(mut self) -> Value {
        if self.leaving.contains(&true) {
            let mut leaving = self.leaving.into_iter();
            self.object.retain(|_, _| !leaving.next().unwrap_or_default());
        }
        self.object.into()
    }
}

impl Opened {
    /// Opens the value that the patch is for. Returns its number too.
    pub(super) fn new(value: Value) -> (Opened, usize) {
        let opened = Opened {
            objects: vec![Patched::new(value, None)],
            inner: HashMap::default(),
        };
        (opened, 0)
    }

    /// Opens the value of the last member with the key in an object, or of a new member. Returns its number.
    pub(super) fn open(&mut self, object: usize, key: &str) -> usize {
        let number = self.objects.len();
        let Some(patched) = self.objects.get_mut(object) else {
            return object;
        };
        let position = patched.last_or_new(key);
        let place = (object, position);
        if let Some(&known) = self.inner.get(&place) {
            return known;
        }
        let value = patched.object.value_at_mut(position).map(Value::take).unwrap_or_default();
        self.inner.insert(place, number);
        self.objects.push(Patched::new(value, Some(place)));
        number
    }

    /// Sets the value of the last member with the key in an object, or adds a member.
    pub(super) fn set(&mut self, object: usize, key: &str, value: Value) {
        if let Some(patched) = self.objects.get_mut(object) {
            let position = patched.last_or_new(key);
            if let Some(known) = patched.object.value_at_mut(position) {
                *known = value;
            }
            self.forget(object, position);
        }
    }

    /// Removes the members with the key from an object, if there are any.
    pub(super) fn remove(&mut self, object: usize, key: &str) {
        if let Some(patched) = self.objects.get_mut(object)
            && let Some(last) = patched.last(key)
        {
            patched.mark(key, last);
            self.forget(object, last);
        }
    }

    /// Lets go of the object that was taken out of a member, because the member gets another value or none.
    fn forget(&mut self, object: usize, position: usize) {
        if let Some(inner) = self.inner.remove(&(object, position)).and_then(|inner| self.objects.get_mut(inner)) {
            inner.place = None;
        }
    }

    /// Puts every object back into the one around it, and returns the outermost one.
    pub(super) fn close(mut self) -> Value {
        let mut last = Value::Null;
        while let Some(patched) = self.objects.pop() {
            let place = patched.place;
            last = patched.close();
            if let Some((object, position)) = place
                && let Some(outer) = self.objects.get_mut(object)
                && let Some(member) = outer.object.value_at_mut(position)
            {
                *member = last.take();
            }
        }
        last
    }
}
