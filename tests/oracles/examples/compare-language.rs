//! Compares the answers of a JSON parser in another language with the reference, for `tests/oracles/languages/compare-languages.sh`.
//!
//! The arguments are the name of the language and a file that lists the paths of the texts. Standard input has one answer
//! for each path: `accept` and the value written as JSON, `refuse`, or `limit`. The other languages keep one of two
//! members with the same key and most read numbers as doubles, so values are compared only as far as that goes.

use std::{
    env,
    fs,
    io::{self, BufRead},
    process::ExitCode,
};

use jstrict_oracles::{
    equality,
    event::{Event, Number, any_number, repeats_a_key},
    float_text,
    reference,
};

/// What came of the answer to one text.
enum Outcome {
    /// Both sides say the same, and the values are equal.
    Same,
    /// Both sides accept the text, and the other language does not keep enough of the value to compare it.
    SameAnswer,
    /// The other language stops at a limit of its own.
    Limit,
    /// jq accepts a text that is no JSON, because it reads numbers and streams by rules of its own.
    Lenient,
    /// The two sides differ.
    Different(&'static str),
}

fn main() -> io::Result<ExitCode> {
    let mut arguments = env::args().skip(1);
    let (Some(language), Some(list)) = (arguments.next(), arguments.next()) else {
        return Err(io::Error::other("the arguments are a language and a file with paths"));
    };
    let list = fs::read_to_string(list)?;
    let mut answers = io::stdin().lock().lines();
    let (mut same, mut same_answer, mut limits, mut lenient, mut different) = (0, 0, 0, 0, 0);
    for path in list.lines() {
        let answer = answers.next().ok_or_else(|| io::Error::other("there are fewer answers than paths"))??;
        match compare(&language, &fs::read(path)?, &answer) {
            Outcome::Same => same += 1,
            Outcome::SameAnswer => same_answer += 1,
            Outcome::Limit => limits += 1,
            Outcome::Lenient => lenient += 1,
            Outcome::Different(how) => {
                different += 1;
                println!("{language} {how} {path}");
            }
        }
    }
    println!(
        "{language}: {same} the same, {same_answer} accepted without comparing values, {limits} past a limit, {lenient} accepted by its own rules, {different} different"
    );
    Ok(if different == 0 && answers.next().is_none() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Compares the answer of a language to a text with that of the reference.
fn compare(language: &str, text: &[u8], answer: &str) -> Outcome {
    let expected = reference::read(text);
    match (expected, answer.strip_prefix("accept ")) {
        (_, None) if answer == "limit" => Outcome::Limit,
        (_, None) if answer != "refuse" => Outcome::Different("gives no answer that the scripts have for"),
        (Err(_), None) => Outcome::Same,
        (Ok(_), None) => Outcome::Different("refuses"),
        (Err(_), Some(_)) if language == "jq" => Outcome::Lenient,
        (Err(_), Some(_)) => Outcome::Different("accepts"),
        (Ok(expected), Some(_)) if repeats_a_key(&expected.events) || any_number(&expected.events, is_past_a_double) => Outcome::SameAnswer,
        (Ok(expected), Some(found)) => {
            let Ok(found) = reference::read(found.as_bytes()) else {
                return Outcome::Different("writes no JSON for");
            };
            match equality::equal(&as_doubles(expected.events), &as_doubles(found.events)) {
                Some(true) => Outcome::Same,
                Some(false) | None => Outcome::Different("reads another value from"),
            }
        }
    }
}

/// Whether the nearest double of a number is an infinity.
fn is_past_a_double(text: &str) -> bool {
    text.parse().is_ok_and(f64::is_infinite)
}

/// The events with each number replaced by its nearest double.
fn as_doubles(mut events: Vec<Event>) -> Vec<Event> {
    for event in &mut events {
        if let Event::Number(Number::Text(text)) = event
            && let Some(double) = text.parse().ok().and_then(float_text::double)
        {
            *text = double;
        }
    }
    events
}
