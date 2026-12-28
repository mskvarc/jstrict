//! How the list of nodes grows. A text isn't needed for that, only where its nodes start.

use crate::document::{
    builder::{BYTES_PER_NODE, SAMPLE, TableBuilder},
    table::NodeKind,
};

/// Adds nodes at `starts` to the table of a text of `length` bytes. Returns how many there are, how often the list had
/// to grow and its capacity at the end.
fn grown(length: usize, starts: impl Iterator<Item = usize>) -> (usize, usize, usize) {
    let mut table = TableBuilder::new(length);
    let (mut capacity, mut times) = (table.nodes.capacity(), 0);
    for start in starts {
        table.add(NodeKind::Null, 0, start, start + 1).unwrap();
        times += usize::from(table.nodes.capacity() != capacity);
        capacity = table.nodes.capacity();
    }
    (table.nodes.len(), times, capacity)
}

#[test]
fn a_long_text_gets_space_for_all_its_nodes_after_the_first_part() {
    let length = 3 * SAMPLE;
    for step in [1, 2, 4, BYTES_PER_NODE - 1].into_iter().skip(if cfg!(miri) { 2 } else { 0 }) {
        let (nodes, times, capacity) = grown(length, (0..length).step_by(step));
        assert_eq!(times, 1, "one node for {step} bytes");
        assert!(capacity <= nodes + nodes / 8 + 2, "space for {capacity} nodes, and there are {nodes}");
    }
}

#[test]
fn a_text_whose_values_get_shorter_makes_the_list_grow_twice() {
    let length = if cfg!(miri) { 2 * SAMPLE } else { 32 * SAMPLE };
    let dense = length / 2..length;
    let (nodes, times, capacity) = grown(length, (0..length / 2).step_by(1000).chain(dense));
    assert!(times <= 2, "{times} times");
    assert!(capacity <= 2 * nodes, "space for {capacity} nodes, and there are {nodes}");
}

#[test]
fn a_list_that_gets_space_for_a_part_of_the_text_doubles_behind_it() {
    let (nodes, times, capacity) = grown(4096, 0..20_000);
    assert!(times <= 8 && capacity <= 2 * nodes, "{times} times, space for {capacity} nodes");
}
