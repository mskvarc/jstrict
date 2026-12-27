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
//!
//! Most containers have no container inside. [`Open::next`] goes through such a pair in one loop, so it never waits in
//! the list of open containers.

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
enum Open<'a, S: Side<'a>> {
    /// The remaining items of two arrays.
    Arrays(S::Items, S::Items),
    /// Two objects.
    Objects(Objects<'a, S>),
}

/// Two objects whose members are being compared.
struct Objects<'a, S: Side<'a>> {
    /// The left object.
    left: S::Object,
    /// The right object.
    right: S::Object,
    /// The remaining members of the left object.
    members: S::Members,
    /// The remaining members of the right object, for as long as both have their keys in the same order.
    beside: Option<S::Members>,
    /// The key of the member that the walk has stopped at, or `None` before it has stopped at one.
    key: Option<S::Text>,
}

/// Where the walk through a pair of containers stops.
enum Next<S> {
    /// At two parts that have to be the same and aren't both spelled alike without parts of their own.
    Pair(S, S),
    /// At the end, because all parts are the same.
    End,
    /// At a member that has no partner it could be the same as.
    Mismatch,
}

impl<'a, S: Side<'a>> Open<'a, S> {
    /// Goes on to the next two parts that somebody has to look at.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the walk runs this for every pair, and a call takes longer than it does"
    )]
    #[inline(always)]
    fn next(&mut self, rule: Rule) -> Next<S> {
        match self {
            Open::Arrays(left, right) => loop {
                match (left.next(), right.next()) {
                    (Some(left), Some(right)) if left.is_same_leaf(right) => {}
                    (Some(left), Some(right)) => return Next::Pair(left, right),
                    (None, _) | (_, None) => return Next::End,
                }
            },
            Open::Objects(objects) => objects.next(rule),
        }
    }

    /// Whether both objects repeat the current key, so that its member could also be the same as a member other than
    /// its partner.
    fn has_other_partners(&self) -> bool {
        match self {
            Open::Arrays(_, _) => false,
            Open::Objects(objects) => objects.key.is_some_and(|key| {
                let matches = (S::matches(objects.left, key), S::matches(objects.right, key));
                matches!(matches, (Matches::Several, Matches::Several))
            }),
        }
    }

    /// Returns both objects if the left one repeats a key.
    fn repeating(&self) -> Option<(ValueRef<'a>, ValueRef<'a>)> {
        match self {
            Open::Arrays(_, _) => None,
            Open::Objects(objects) => {
                let (left, right): (ObjectRef<'a>, ObjectRef<'a>) = (objects.left.into(), objects.right.into());
                left.duplicates().next().map(|_| (left.into(), right.into()))
            }
        }
    }
}

impl<'a, S: Side<'a>> Objects<'a, S> {
    /// Goes on to the next two members that somebody has to look at.
    #[expect(
        clippy::inline_always,
        reason = "the loop of the walk runs this for every pair, and a call takes longer than it does"
    )]
    #[inline(always)]
    fn next(&mut self, rule: Rule) -> Next<S> {
        let Some(beside) = &mut self.beside else {
            return self.next_by_key(None);
        };
        loop {
            let (Some((key, value)), Some((other, partner))) = (self.members.next(), beside.next()) else {
                return Next::End;
            };
            if !S::is_same_text(key, other) {
                self.beside = None;
                return match rule {
                    Rule::Meaning => self.next_by_key(Some((key, value))),
                    Rule::Text => Next::Mismatch,
                };
            }
            if !value.is_same_leaf(partner) {
                self.key = Some(key);
                return Next::Pair(value, partner);
            }
        }
    }

    /// Returns `member`, or the next one if that's `None`, with the only member of the right object that can be the
    /// same. Kept out of line, because most equal objects have the same order.
    ///
    /// Both objects have the same number of members. So if every key of the left object occurs exactly once in each of
    /// them, every member of the right object is the partner of one member.
    #[inline(never)]
    fn next_by_key(&mut self, member: Option<(S::Text, S)>) -> Next<S> {
        let Some((key, value)) = member.or_else(|| self.members.next()) else {
            return Next::End;
        };
        self.key = Some(key);
        match (S::matches(self.left, key), S::matches(self.right, key)) {
            (Matches::One(_), Matches::One(partner)) => Next::Pair(value, partner),
            (Matches::None | Matches::One(_) | Matches::Several, Matches::None | Matches::Several) | (Matches::None | Matches::Several, Matches::One(_)) => {
                Next::Mismatch
            }
        }
    }
}

/// How two values compare before anyone looks at their parts.
enum Outside<'a, S: Side<'a>> {
    /// They're the same, and have no parts.
    Same,
    /// They differ, whatever their parts are.
    Different,
    /// They're the same if their parts are.
    Open(Open<'a, S>),
}

/// Whether two values are the same by `rule`.
///
/// `are_equal` compares two objects that differ somewhere and of which the left one repeats a key. The walk never gives
/// it a part of a value twice, so it may take time linear in the objects.
pub(super) fn are_same<'a>(left: ValueRef<'a>, right: ValueRef<'a>, rule: Rule, are_equal: impl FnMut(ValueRef<'a>, ValueRef<'a>) -> bool) -> bool {
    match (Part::of_a_value(left), Part::of_a_value(right)) {
        (Some(left), Some(right)) => walk(left, right, rule, are_equal),
        (None, _) | (_, None) => walk(left.part(), right.part(), rule, are_equal),
    }
}

/// Walks through two values and returns whether they're the same.
fn walk<'a, S: Side<'a>>(left: Part<'a, S>, right: Part<'a, S>, rule: Rule, mut are_equal: impl FnMut(ValueRef<'a>, ValueRef<'a>) -> bool) -> bool {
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
        if descend(&mut innermost, &mut around, rule) {
            let Some(open) = around.pop() else { return true };
            innermost = open;
            unique = unique.min(around.len() + 1);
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

/// Goes on with the innermost pair of containers until the one that is innermost then ends, and returns `true`. Returns
/// `false` at a difference.
///
/// A pair inside takes the place of `innermost` only if there's something to look at in it, and `innermost` then waits
/// in `around`.
#[inline]
fn descend<'a, S: Side<'a>>(innermost: &mut Open<'a, S>, around: &mut Vec<Open<'a, S>>, rule: Rule) -> bool {
    'parts: loop {
        let mut next = innermost.next(rule);
        loop {
            let (left, right) = match next {
                Next::Pair(left, right) => (left, right),
                Next::End => return true,
                Next::Mismatch => return false,
            };
            let mut inner = match compare_outside(left.part(), right.part(), rule) {
                Outside::Same => continue 'parts,
                Outside::Different => return false,
                Outside::Open(inner) => inner,
            };
            next = inner.next(rule);
            if matches!(next, Next::End) {
                continue 'parts;
            }
            around.push(mem::replace(innermost, inner));
        }
    }
}

/// Returns the outermost pair of open objects of which the left one repeats a key, and how many containers are around
/// it. The first `unique` containers are known not to repeat one.
fn outermost_repeating<'a, S: Side<'a>>(around: &[Open<'a, S>], innermost: &Open<'a, S>, unique: usize) -> Option<(usize, ValueRef<'a>, ValueRef<'a>)> {
    let mut open = around.iter().chain([innermost]).enumerate().skip(unique);
    open.find_map(|(position, open)| {
        let (left, right) = open.repeating()?;
        Some((position, left, right))
    })
}

/// Compares two values without looking at their parts.
#[expect(
    clippy::inline_always,
    reason = "the loop of the walk runs this for every pair, and a call takes longer than it does"
)]
#[inline(always)]
fn compare_outside<'a, S: Side<'a>>(left: Part<'a, S>, right: Part<'a, S>, rule: Rule) -> Outside<'a, S> {
    let is_same = match (left, right) {
        (Part::Null, Part::Null) => true,
        (Part::Bool(left), Part::Bool(right)) => left == right,
        (Part::Number(left), Part::Number(right)) => S::is_same_number(left, right, rule),
        (Part::String(left), Part::String(right)) => S::is_same_text(left, right),
        (Part::Array(left), Part::Array(right)) if left.len() == right.len() => return Outside::Open(Open::Arrays(left, right)),
        (Part::Object(left, members), Part::Object(right, beside)) if members.len() == beside.len() => {
            return Outside::Open(Open::Objects(Objects {
                left,
                right,
                members,
                beside: Some(beside),
                key: None,
            }));
        }
        (Part::Null | Part::Bool(_) | Part::Number(_) | Part::String(_) | Part::Array(_) | Part::Object(_, _), _) => false,
    };
    if is_same { Outside::Same } else { Outside::Different }
}
