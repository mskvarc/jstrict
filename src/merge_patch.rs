//! JSON Merge Patch (RFC 7396).
//!
//! Section 2 describes the merge as a function that calls itself for each member. Here a list takes the place of those
//! calls, so no patch is too deep. `opened` has every object that the patch reaches into. Such an object isn't in the
//! one around it, which has `null` in its place until the whole patch has been applied. So a patch that repeats a key
//! finds the object again, and no object is gone through more than once.

mod opened;
#[cfg(test)]
mod tests;

use crate::{merge_patch::opened::Opened, value::Value, value_ref::ValueRef};
use alloc::vec;

impl Value {
    /// Changes the value as a JSON Merge Patch (RFC 7396) says.
    ///
    /// Each member of the patch sets the member with the same key. If both values are objects, they're merged in the
    /// same way, at any depth. A member of the patch that is `null` removes the member. Everything else stays. An array
    /// is replaced as a whole, and so is the value itself if the patch isn't an object.
    ///
    /// So a patch can't set a member to `null`. If your data needs that, use
    /// [`merge_patch_with`](Value::merge_patch_with) and choose another sign for a member that has to go.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut order = json!({"id": 7, "note": "fragile", "to": {"city": "Graz", "zip": "8010"}});
    /// order.merge_patch(&json!({"note": null, "to": {"zip": "8020"}, "paid": true}));
    /// assert_eq!(
    ///     order.to_string(),
    ///     r#"{"id":7,"to":{"city":"Graz","zip":"8020"},"paid":true}"#
    /// );
    /// ```
    ///
    /// A member that was there keeps its position, and new ones follow at the end, in the order of the patch. The RFC
    /// doesn't say what happens to a duplicate key. If the patch has one, its members apply one after the other. If the
    /// value has one, the patch changes the last member with the key, or removes all of them.
    pub fn merge_patch<'a>(&mut self, patch: impl Into<ValueRef<'a>>) {
        self.merge_patch_with(patch, ValueRef::is_null);
    }

    /// Same as [`merge_patch`](Value::merge_patch), but you say which values in the patch remove a member.
    ///
    /// The function gets the value of each member of the patch, and of the objects in it, and returns true if the
    /// member has to go. A value for which it returns false is data, also if it's `null`. It's asked once for each of
    /// them, in the order of the patch, and not about the patch itself or about what's inside an array.
    ///
    /// ```
    /// use jstrict::json;
    ///
    /// let mut sensor = json!({"unit": "C", "limit": 40});
    /// let patch = json!({"unit": "(gone)", "limit": null});
    /// sensor.merge_patch_with(&patch, |value| value == "(gone)");
    /// assert_eq!(sensor, json!({"limit": null}));
    /// ```
    ///
    /// If the function panics, the value is `null` afterwards.
    pub fn merge_patch_with<'a>(&mut self, patch: impl Into<ValueRef<'a>>, mut removes: impl FnMut(ValueRef<'a>) -> bool) {
        let patch = patch.into();
        let Some(members) = patch.as_object() else {
            *self = patch.to_value();
            return;
        };
        let (mut opened, root) = Opened::new(self.take());
        let mut patches = vec![(root, members.iter())];
        while let Some((object, members)) = patches.last_mut() {
            let object = *object;
            let Some((key, value)) = members.next() else {
                patches.pop();
                continue;
            };
            if removes(value) {
                opened.remove(object, key);
            } else if let Some(members) = value.as_object() {
                patches.push((opened.open(object, key), members.iter()));
            } else {
                opened.set(object, key, value.to_value());
            }
        }
        *self = opened.close();
    }
}
