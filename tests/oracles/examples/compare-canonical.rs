//! Compares the canonical form that jstrict writes with the one that node writes, for `tests/oracles/languages/compare-texts.sh`.
//!
//! The argument is the file that `write-texts` has written. Standard input has the answer of node to each of its lines.

use std::{
    env,
    fs,
    io::{self, BufRead},
    process::ExitCode,
};

use jstrict_oracles::{
    event::{any_number, repeats_a_key},
    reference,
    subject::SUBJECT,
};

fn main() -> io::Result<ExitCode> {
    let texts = fs::read_to_string(env::args().nth(1).ok_or_else(|| io::Error::other("the argument is a file with texts"))?)?;
    let mut answers = io::stdin().lock().lines();
    let (mut refused, mut same, mut known, mut different) = (0, 0, 0, 0);
    for line in texts.lines() {
        let answer = answers.next().ok_or_else(|| io::Error::other("there are fewer answers than texts"))??;
        let text: String = serde_json::from_str(line)?;
        let canonical = (SUBJECT.canonical)(text.as_bytes());
        let found: Option<String> = serde_json::from_str(&answer).ok();
        match (&canonical, &found) {
            (None, None) if answer == "refuse" => refused += 1,
            (Some(canonical), Some(found)) if canonical == found => same += 1,
            _ if is_known(&text, canonical.is_some(), &answer) => known += 1,
            _ => {
                different += 1;
                println!("{line} has the canonical form {canonical:?} and not {answer}");
            }
        }
    }
    println!("canonical: {refused} refused, {same} the same, {known} different for a known reason, {different} different");
    let is_complete = answers.next().is_none() && same > 0;
    Ok(if different == 0 && is_complete {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Whether node answers otherwise for one of these reasons: its stack ends in a deep value, or it writes a form where RFC 8785
/// has none. That is the case for an object with a duplicate key, for a number that is no double, and for an escape of half a
/// surrogate pair, which the reference refuses as a fault of its own kind.
fn is_known(text: &str, has_canonical: bool, answer: &str) -> bool {
    match reference::read(text.as_bytes()) {
        _ if answer == "limit" => true,
        Ok(reading) => !has_canonical && (repeats_a_key(&reading.events) || any_number(&reading.events, is_past_a_double)),
        Err(fault) => !has_canonical && fault.kind == reference::FaultKind::LoneSurrogate,
    }
}

/// Whether the nearest double of a number is an infinity.
fn is_past_a_double(text: &str) -> bool {
    text.parse().is_ok_and(f64::is_infinite)
}
