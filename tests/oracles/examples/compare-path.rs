//! Compares the path of a fault with the one that `encoding/json/jsontext` of Go gives, for `tests/oracles/languages/compare-texts.sh`.
//!
//! The argument is the file that `write-texts` has written. Standard input has the answer of Go to each of its lines.

use std::{
    env,
    fs,
    io::{self, BufRead},
    process::ExitCode,
};

use jstrict_oracles::reference::{self, FaultKind, Limits, path_of_fault};

fn main() -> io::Result<ExitCode> {
    let texts = fs::read_to_string(env::args().nth(1).ok_or_else(|| io::Error::other("the argument is a file with texts"))?)?;
    let mut answers = io::stdin().lock().lines();
    let (mut whole, mut same, mut known, mut limits, mut different) = (0, 0, 0, 0, 0);
    for line in texts.lines() {
        let answer = answers.next().ok_or_else(|| io::Error::other("there are fewer answers than texts"))??;
        let text: String = serde_json::from_str(line)?;
        let path = path_of_fault(text.as_bytes(), Limits::default());
        let found: Option<String> = serde_json::from_str(&answer).ok();
        match (&path, &found) {
            (_, None) if answer == "limit" => limits += 1,
            (None, None) if answer == "accept" => whole += 1,
            (Some(path), Some(found)) if path == found => same += 1,
            (Some(path), Some(found)) if is_known(&text, path, found) => known += 1,
            _ => {
                different += 1;
                println!("{line} has the path {path:?} and not {answer}");
            }
        }
    }
    println!("path: {whole} are JSON, {same} the same, {known} different for a known reason, {limits} past a limit, {different} different");
    let is_complete = answers.next().is_none() && same > 0;
    Ok(if different == 0 && is_complete {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Whether Go gives the path of the array or object around the value because its rule is another one in these two places: a
/// text that ends behind the comma of an array has no next item, and what stands directly behind a number or a literal name does
/// not belong to it.
fn is_known(text: &str, path: &str, found: &str) -> bool {
    let is_around = path.rsplit_once('/').is_some_and(|(around, _)| around == found);
    let Err(fault) = reference::read(text.as_bytes()) else { return false };
    let front = text.get(..fault.offset).unwrap_or_default();
    let ends_behind_a_comma = fault.kind == FaultKind::UnexpectedEnd && front.trim_end().ends_with(',');
    let is_stuck = fault.kind == FaultKind::Unexpected && front.ends_with(|last: char| last.is_ascii_alphanumeric());
    is_around && (ends_behind_a_comma || is_stuck)
}
