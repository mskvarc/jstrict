//! Every way to put tokens one after the other, as far as a text can still become JSON.
//!
//! A parser stops at the first fault, so what stands behind it changes nothing, and `short_texts` shows that. So only a text
//! without a fault gets another token behind it, and that reaches texts far longer than every text of a few bytes would.

use std::thread;

use jstrict_oracles::reference::{self, FaultKind, Limits};

use crate::{assert_agreement, assert_limits};

/// The tokens of the grammar. The two strings are one key in two spellings. Two numbers side by side are another number, and
/// the letter starts no token.
const TOKENS: [&str; 12] = ["{", "}", "[", "]", ",", ":", "\"a\"", r#""\u0061""#, "0", "null", " ", "x"];

/// The most texts that get another token behind them, which bounds the time.
const STARTS: usize = if cfg!(debug_assertions) { 4_000 } else { 300_000 };

/// The number of tokens that every run reaches.
const TOKENS_AT_LEAST: usize = if cfg!(debug_assertions) { 5 } else { 8 };

/// What a parser may be asked to refuse besides, each on its own and all of it.
const LIMITS: [Limits; 4] = [
    Limits {
        levels: Some(2),
        values: None,
        unique_keys: false,
    },
    Limits {
        levels: None,
        values: Some(3),
        unique_keys: false,
    },
    Limits {
        levels: None,
        values: None,
        unique_keys: true,
    },
    Limits {
        levels: Some(1),
        values: Some(2),
        unique_keys: true,
    },
];

/// Checks each text and gives those that another token can stand behind.
fn check(texts: &[String]) -> Vec<String> {
    let mut open = Vec::new();
    for text in texts {
        assert_agreement(text.as_bytes());
        for limits in LIMITS {
            assert_limits(text.as_bytes(), limits);
        }
        if reference::read(text.as_bytes())
            .err()
            .is_none_or(|fault| fault.kind == FaultKind::UnexpectedEnd)
        {
            open.push(text.clone());
        }
    }
    open
}

/// Checks the texts on every core, in pieces.
fn check_all(texts: &[String]) -> Vec<String> {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        // All threads have started before the first one is waited for.
        let threads: Vec<_> = texts.chunks(texts.len().div_ceil(cores)).map(|piece| scope.spawn(|| check(piece))).collect();
        let mut open = Vec::new();
        for thread in threads {
            open.extend(thread.join().unwrap());
        }
        open
    })
}

#[test]
fn every_parser_agrees_on_every_sequence_of_tokens() {
    let mut starts = vec![String::new()];
    let mut length = 0;
    while starts.len() <= STARTS {
        let texts: Vec<_> = starts.iter().flat_map(|start| TOKENS.map(|token| [start, token].concat())).collect();
        starts = check_all(&texts);
        length += 1;
    }
    assert!(length >= TOKENS_AT_LEAST, "only {length} tokens");
}
