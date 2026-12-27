//! The first duplicate key against a look at every pair of keys.

use crate::{
    document::{Node, Table, TableBuilder},
    parse::{
        duplicates::{SEARCH_INDEXED_FROM, first, first_by},
        padded::Padded,
        parser,
    },
    scan::baseline,
};
use alloc::{format, string::String, vec::Vec};
use core::cell::Cell;

/// The text of one object with these keys, and its nodes.
fn object(keys: &[String]) -> (Padded, Table) {
    let members: Vec<_> = keys.iter().map(|key| format!("\"{key}\":0")).collect();
    let text = Padded::copy(&format!("{{{}}}", members.join(","))).unwrap();
    let mut table = TableBuilder::new(text.text().len());
    parser::read(&text.lend(), &mut table, baseline()).unwrap();
    let (table, _) = table.finish();
    (text, table)
}

/// The positions in the keys of one object of the first duplicate and of the member it repeats.
fn found(keys: &[String]) -> Option<(usize, usize)> {
    let (text, table) = object(keys);
    let duplicate = first(text.text(), &table).unwrap()?;
    let position = |start: u32| table.keys(0).position(|(_, key)| key.start == start);
    Some((position(duplicate.first.start)?, position(duplicate.second.start)?))
}

/// The positions that [`found`] has to give, by a look at every pair of keys.
fn expected(keys: &[String]) -> Option<(usize, usize)> {
    let earlier = |position: usize| keys[..position].iter().position(|key| *key == keys[position]);
    (0..keys.len()).find_map(|position| Some((earlier(position)?, position)))
}

#[test]
fn the_first_duplicate_is_found_in_objects_of_every_size() {
    let step = if cfg!(miri) { 37 } else { 1 };
    for count in [2, 3, SEARCH_INDEXED_FROM - 1, SEARCH_INDEXED_FROM, SEARCH_INDEXED_FROM + 9] {
        let distinct: Vec<String> = (0..count).map(|number| format!("key {number}")).collect();
        assert_eq!(found(&distinct), None, "{count} keys");
        for second in (1..count).step_by(step) {
            for first in (0..second).step_by(step) {
                let mut keys = distinct.clone();
                keys[second] = keys[first].clone();
                // A later pair, which must not be found.
                if second + 1 < count {
                    keys[count - 1] = keys[0].clone();
                }
                assert_eq!(found(&keys), expected(&keys), "{first} and {second} of {count}");
                assert_eq!(found(&keys), Some((first, second)));
            }
        }
    }
}

/// A search that compares every key with every other one reads millions of them here.
#[test]
fn the_search_reads_each_key_a_few_times() {
    let count = if cfg!(miri) { 100 } else { 10_000 };
    for different in [1, 100, count] {
        let keys: Vec<String> = (0..count).map(|number| format!("key {}", number % different)).collect();
        let (text, table) = object(&keys);
        let looked = Cell::new(0);
        let key = |key: Node| {
            looked.set(looked.get() + 1);
            table.key(text.text(), key)
        };
        assert_eq!(first_by(&table, key).unwrap().is_some(), different < count);
        assert!(
            looked.get() <= 2 * count + 100,
            "{} of {count} keys, {different} of them different",
            looked.get()
        );
    }
}
