//! Pairs of texts whose values are close to each other: equal, equal but for the order of members or the spelling of a
//! number, or different in one place.
//!
//! Two texts made at random are almost never equal. So the second one of a pair is a copy of the first, in which members
//! change places, numbers and strings are spelled in another way, and now and then a part is another one. Keys repeat
//! often, on every level, because that is where equality is hard.

use std::fmt::Write;

/// The deepest nesting of a value.
const DEPTH: usize = 4;

/// Spellings of the same values. Those of one line are equal, and no others are.
const LEAVES: [&[&str]; 15] = [
    &["1", "1.0", "10e-1", "0.1E+1"],
    &["100", "1e2", "1.00E+2"],
    &["-1", "-1.0", "-10e-1"],
    &["0", "-0", "0.0", "0e99"],
    &["1.5", "15e-1"],
    &["9007199254740993", "9007199254740993.0"],
    &["9007199254740992", "9007199254740.992e3"],
    &["1e99999999999999999999999999", "10e99999999999999999999999998"],
    &[r#""a""#, r#""\u0061""#],
    &[r#""1""#],
    &[r#""\n""#, r#""\u000a""#],
    &[r#""\t""#, r#""\u0009""#],
    &["null"],
    &["true"],
    &["false"],
];

/// Spellings of keys, those of one line for the same one.
const KEYS: [&[&str]; 4] = [
    &[r#""a""#, r#""\u0061""#],
    &[r#""b""#],
    &[r#""""#],
    &[r#""a longer key \n""#, r#""a longer key \u000a""#],
];

/// Numbers that look random and are the same in every run.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    /// Another sequence for each seed.
    #[must_use]
    pub const fn new(seed: u64) -> Random {
        Random(seed)
    }

    /// A number below `bound`, which is not 0.
    pub fn below(&mut self, bound: usize) -> usize {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((mixed ^ mixed >> 31) >> 33).unwrap_or_default() % bound
    }
}

/// A value whose spelling is open.
#[derive(Clone)]
enum Tree {
    /// One of [`LEAVES`].
    Leaf(usize),
    /// An array.
    Array(Vec<Tree>),
    /// An object, whose keys are among [`KEYS`], or numbers from there on.
    Object(Vec<(usize, Tree)>),
}

/// Two texts. `below` chooses a number below the one it is given, so it decides everything about them.
pub fn pair(below: &mut impl FnMut(usize) -> usize) -> (String, String) {
    let left = tree(DEPTH, below);
    let mut right = left.clone();
    // Half of the pairs have no other difference than the order and the spelling.
    let changes = below(2) * 12;
    vary(&mut right, changes, below);
    (text(&left, below), text(&right, below))
}

/// A value with at most `depth` levels.
fn tree(depth: usize, below: &mut impl FnMut(usize) -> usize) -> Tree {
    match below(if depth == 0 { 3 } else { 9 }) {
        0..3 => Tree::Leaf(below(LEAVES.len())),
        3..5 => Tree::Array((0..below(4)).map(|_| tree(depth - 1, below)).collect()),
        5..8 => Tree::Object((0..below(5)).map(|_| (below(KEYS.len()), tree(depth - 1, below))).collect()),
        // Large enough for an index, in which few or many keys repeat.
        _ => {
            let (members, keys) = (below(100), 1 + below(400));
            Tree::Object((0..members).map(|_| (below(keys), tree(0, below))).collect())
        }
    }
}

/// Puts members in another order, and replaces about one part in `changes`, or none if that is 0.
fn vary(tree: &mut Tree, changes: usize, below: &mut impl FnMut(usize) -> usize) {
    if changes > 0 && below(changes) == 0 {
        *tree = self::tree(1, below);
    }
    match tree {
        Tree::Leaf(_) => {}
        Tree::Array(items) => {
            for item in items {
                vary(item, changes, below);
            }
        }
        Tree::Object(members) => {
            for (key, value) in &mut *members {
                if changes > 0 && below(4 * changes) == 0 {
                    *key = below(KEYS.len());
                }
                vary(value, changes, below);
            }
            if below(2) == 0 {
                for place in 1..members.len() {
                    members.swap(place, below(place + 1));
                }
            }
        }
    }
}

/// One of several spellings.
fn spelled(spellings: &[&str], below: &mut impl FnMut(usize) -> usize) -> String {
    spellings.get(below(spellings.len())).copied().unwrap_or_default().to_owned()
}

/// The text of a value, in any spelling.
fn text(tree: &Tree, below: &mut impl FnMut(usize) -> usize) -> String {
    match tree {
        Tree::Leaf(leaf) => LEAVES.get(*leaf).map_or_default(|spellings| spelled(spellings, below)),
        Tree::Array(items) => {
            let items: Vec<_> = items.iter().map(|item| text(item, below)).collect();
            format!("[{}]", items.join(","))
        }
        Tree::Object(members) => {
            let mut all = String::from("{");
            for (place, (key, value)) in members.iter().enumerate() {
                let key = KEYS.get(*key).map_or_else(|| format!("\"{key}\""), |spellings| spelled(spellings, below));
                let comma = if place == 0 { "" } else { "," };
                let written = write!(all, "{comma}{key}:");
                debug_assert!(written.is_ok(), "a String takes every text");
                all += &text(value, below);
            }
            all + "}"
        }
    }
}

#[cfg(test)]
mod tests;
