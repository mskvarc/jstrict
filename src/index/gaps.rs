//! Removes items from the middle of a list.

use alloc::vec::Vec;

/// Removes the items at the positions `gone`, which are in order. The others stay in their order.
pub(crate) fn remove_positions<T>(list: &mut Vec<T>, gone: &[usize]) {
    // The loop at the end moves each block between two removed positions as a whole. That costs a step for each item
    // and one for each pair of removed positions. Here there are too many such pairs, so the items are moved one by
    // one.
    if gone.len() > list.len() / gone.len().max(1) {
        let (mut gone, mut position) = (gone.iter().peekable(), 0);
        list.retain(|_| {
            let stays = gone.next_if(|&&gone| gone == position).is_none();
            position += 1;
            stays
        });
        return;
    }
    let ends = gone.iter().skip(1).copied().chain([list.len()]);
    for ((&at, end), count) in gone.iter().zip(ends).zip(1..) {
        // The `count` removed items are directly before the block and swap places with it.
        if let Some(block) = list.get_mut(at + 1 - count..end) {
            block.rotate_left(count);
        }
    }
    list.truncate(list.len() - gone.len());
}
