//! Compares two values side by side.
//!
//! The walk takes the parts of both values in pairs. Items are paired by position, and so are members as long as the
//! keys agree. From the first two keys that differ on, it looks each member up by its key. So values with the same
//! order are compared in one pass over both, without a lookup.
//!
//! Two parts that differ settle the answer if every open member around them has a key of its own, because such a member
//! can only be the same as its partner. That isn't so if both objects repeat the key of an open member, since it could
//! then be the same as another member with that key. In that case the walk hands the outermost open object that repeats
//! any key to `classes`, together with its partner, and continues after them if they're equal. No object around those
//! two repeats a key, so nothing is handed over twice, and the walk takes linear time.

use crate::{
    compare::side::{Part, Side},
    number::Number,
    same_text::is_same,
    value::Matches,
    value_ref::{ObjectRef, ValueRef},
};
use alloc::vec::Vec;
use core::mem;

/// What counts as the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    /// Compares the meaning: numbers by their value, and members in any order.
    Meaning,
    /// Compares the text without whitespace and escapes: numbers as written, and members in their order.
    Text,
}

impl Rule {
    /// Whether two numbers are the same.
    #[inline]
    pub(super) fn is_same_number(self, left: &Number, right: &Number) -> bool {
        is_same(left.as_str(), right.as_str()) || self == Rule::Meaning && left == right
    }
}

/// Two containers of the same kind and length whose parts are being compared.
enum Open<'l, 'r, L: Side<'l>, R: Side<'r>> {
    /// The remaining items of two arrays.
    Arrays(L::Items, R::Items),
    /// Two objects.
    Objects(Objects<'l, 'r, L, R>),
}

/// Two objects whose members are being compared.
struct Objects<'l, 'r, L: Side<'l>, R: Side<'r>> {
    /// The left object.
    left: L::Object,
    /// The right object.
    right: R::Object,
    /// The remaining members of the left object.
    members: L::Members,
    /// The remaining members of the right object, for as long as both have their keys in the same order.
    beside: Option<R::Members>,
    /// The key of the member that is being compared.
    key: &'l str,
}

/// What comes next in a pair of containers.
enum Next<L, R> {
    /// Two parts that have to be the same.
    Pair(L, R),
    /// Nothing, because every part has been compared.
    End,
    /// A member that has no partner it could be the same as.
    Mismatch,
}

impl<'l, 'r, L: Side<'l>, R: Side<'r>> Open<'l, 'r, L, R> {
    /// Moves to the next two parts.
    #[inline]
    fn next(&mut self, rule: Rule) -> Next<L, R> {
        match self {
            Open::Arrays(left, right) => match (left.next(), right.next()) {
                (Some(left), Some(right)) => Next::Pair(left, right),
                (None, _) | (_, None) => Next::End,
            },
            Open::Objects(objects) => objects.next(rule),
        }
    }

    /// Whether both objects repeat the current key, so that its member could also be the same as a member other than
    /// its partner.
    fn has_other_partners(&self) -> bool {
        match self {
            Open::Arrays(_, _) => false,
            Open::Objects(objects) => {
                let matches = (L::matches(objects.left, objects.key), R::matches(objects.right, objects.key));
                matches!(matches, (Matches::Several, Matches::Several))
            }
        }
    }

    /// Returns both objects if the left one repeats a key.
    fn repeating(&self) -> Option<(ValueRef<'l>, ValueRef<'r>)> {
        match self {
            Open::Arrays(_, _) => None,
            Open::Objects(objects) => {
                let (left, right): (ObjectRef<'l>, ObjectRef<'r>) = (objects.left.into(), objects.right.into());
                left.duplicates().next().map(|_| (left.into(), right.into()))
            }
        }
    }
}

impl<'l, 'r, L: Side<'l>, R: Side<'r>> Objects<'l, 'r, L, R> {
    /// Returns the next member of the left object, with the only member of the right one that can be the same.
    #[inline]
    fn next(&mut self, rule: Rule) -> Next<L, R> {
        let Some((key, value)) = self.members.next() else {
            return Next::End;
        };
        self.key = key;
        if let Some((other, partner)) = self.beside.as_mut().and_then(Iterator::next)
            && is_same(key, other)
        {
            return Next::Pair(value, partner);
        }
        self.beside = None;
        match rule {
            Rule::Meaning => self.partner(key, value),
            Rule::Text => Next::Mismatch,
        }
    }

    /// Pairs the member with this key and this value with its partner in the right object.
    ///
    /// Both objects have the same number of members. So if every key of the left object occurs exactly once in each of
    /// them, every member of the right object is the partner of one member.
    fn partner(&self, key: &str, value: L) -> Next<L, R> {
        match (L::matches(self.left, key), R::matches(self.right, key)) {
            (Matches::One(_), Matches::One(partner)) => Next::Pair(value, partner),
            (Matches::None | Matches::One(_) | Matches::Several, Matches::None | Matches::Several) | (Matches::None | Matches::Several, Matches::One(_)) => {
                Next::Mismatch
            }
        }
    }
}

/// How two values compare before anyone looks at their parts.
enum Outside<'l, 'r, L: Side<'l>, R: Side<'r>> {
    /// They're the same, and have no parts.
    Same,
    /// They differ, whatever their parts are.
    Different,
    /// They're the same if their parts are.
    Open(Open<'l, 'r, L, R>),
}

/// Whether two values are the same by `rule`.
///
/// `are_equal` compares two objects that differ somewhere and of which the left one repeats a key. The walk never gives
/// it a part of a value twice, so it may take time linear in the objects.
pub(super) fn are_same<'l, 'r>(left: ValueRef<'l>, right: ValueRef<'r>, rule: Rule, are_equal: impl FnMut(ValueRef<'l>, ValueRef<'r>) -> bool) -> bool {
    match (Part::of_a_value(left), Part::of_a_value(right)) {
        (Some(left), Some(right)) => walk(left, right, rule, are_equal),
        (None, _) | (_, None) => walk(left.part(), right.part(), rule, are_equal),
    }
}

/// Walks through two values and returns whether they're the same.
fn walk<'l, 'r, L: Side<'l>, R: Side<'r>>(
    left: Part<'l, L>,
    right: Part<'r, R>,
    rule: Rule,
    mut are_equal: impl FnMut(ValueRef<'l>, ValueRef<'r>) -> bool,
) -> bool {
    let mut innermost = match compare_outside(left, right, rule) {
        Outside::Same => return true,
        Outside::Different => return false,
        Outside::Open(open) => open,
    };
    let mut around = Vec::new();
    // How many of the open containers, counted from the outermost one, are known not to repeat a key. This way each one
    // is only checked once.
    let mut unique = 0;
    loop {
        let is_same = match innermost.next(rule) {
            Next::Pair(left, right) => match compare_outside(left.part(), right.part(), rule) {
                Outside::Same => true,
                Outside::Different => false,
                Outside::Open(open) => {
                    around.push(mem::replace(&mut innermost, open));
                    true
                }
            },
            Next::End => {
                let Some(open) = around.pop() else { return true };
                innermost = open;
                unique = unique.min(around.len() + 1);
                true
            }
            Next::Mismatch => false,
        };
        if is_same {
            continue;
        }
        // If none of the open members has another possible partner, the difference is final.
        if !around.iter().chain([&innermost]).skip(unique).any(Open::has_other_partners) {
            return false;
        }
        let Some((position, left, right)) = outermost_repeating(&around, &innermost, unique) else {
            return false;
        };
        if !are_equal(left, right) {
            return false;
        }
        // Those two objects are done, and so is everything in them.
        around.truncate(position);
        let Some(open) = around.pop() else { return true };
        innermost = open;
        unique = position;
    }
}

/// Returns the outermost pair of open objects of which the left one repeats a key, and how many containers are around
/// it. The first `unique` containers are known not to repeat one.
fn outermost_repeating<'l, 'r, L: Side<'l>, R: Side<'r>>(
    around: &[Open<'l, 'r, L, R>],
    innermost: &Open<'l, 'r, L, R>,
    unique: usize,
) -> Option<(usize, ValueRef<'l>, ValueRef<'r>)> {
    let mut open = around.iter().chain([innermost]).enumerate().skip(unique);
    open.find_map(|(position, open)| {
        let (left, right) = open.repeating()?;
        Some((position, left, right))
    })
}

/// Compares two values without looking at their parts.
#[inline]
fn compare_outside<'l, 'r, L: Side<'l>, R: Side<'r>>(left: Part<'l, L>, right: Part<'r, R>, rule: Rule) -> Outside<'l, 'r, L, R> {
    let is_same = match (left, right) {
        (Part::Null, Part::Null) => true,
        (Part::Bool(left), Part::Bool(right)) => left == right,
        (Part::Number(left), Part::Number(right)) => rule.is_same_number(left, right),
        (Part::String(left), Part::String(right)) => is_same(left, right),
        (Part::Array(left), Part::Array(right)) if left.len() == right.len() => return Outside::Open(Open::Arrays(left, right)),
        (Part::Object(left, members), Part::Object(right, beside)) if members.len() == beside.len() => {
            return Outside::Open(Open::Objects(Objects {
                left,
                right,
                members,
                beside: Some(beside),
                key: "",
            }));
        }
        (Part::Null | Part::Bool(_) | Part::Number(_) | Part::String(_) | Part::Array(_) | Part::Object(_, _), _) => false,
    };
    if is_same { Outside::Same } else { Outside::Different }
}
