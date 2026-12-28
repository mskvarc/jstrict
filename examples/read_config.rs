//! How do I show someone the mistake in their configuration file?
//!
//! You need this when people write the file by hand. An error has the line and the column, so you can print the line and
//! put a mark under the mistake.
//!
//! `{error}` already ends with the line and the column. If you print them yourself, use `{error:#}`, or they are there
//! twice. A column counts characters and not bytes, so the mark is in the right place even after an `é`. A tab counts as
//! one character too, so print it as one space.

use jstrict::Error;
use serde::Deserialize;

/// The contents of the file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    /// The name or address to listen on.
    host: String,
    /// The port, which has to fit into 16 bits.
    port: u16,
}

/// Returns the message in the form `path:line:column: message`, which editors understand, and the line with a mark.
fn report(path: &str, text: &str, error: &Error) -> String {
    let Some(at) = error.location() else {
        return format!("{path}: {error}");
    };
    let line = text.lines().nth(at.line() - 1).unwrap_or_default().replace('\t', " ");
    let mark = " ".repeat(at.column() - 1);
    format!("{path}:{}:{}: {error:#}\n{line}\n{mark}^", at.line(), at.column())
}

/// Reads the file, or returns the message for the person who wrote it.
fn read(text: &str) -> Result<Config, String> {
    jstrict::from_str(text).map_err(|error| report("config.json", text, &error))
}

fn main() -> Result<(), String> {
    let config = read("{\n  \"host\": \"localhost\",\n  \"port\": 8080\n}")?;
    assert_eq!((config.host.as_str(), config.port), ("localhost", 8080));

    // The number is JSON, but it doesn't fit the type.
    let message = read("{\n  \"host\": \"café\", \"port\": 80800\n}").err();
    let expected = [
        "config.json:2:27: expected u16, found 80800",
        "  \"host\": \"café\", \"port\": 80800",
        "                          ^",
    ];
    assert_eq!(message, Some(expected.join("\n")));

    // A comment isn't JSON.
    let message = read("{\n  \"port\": 8080, // the default\n}").err();
    assert!(message.is_some_and(|message| message.starts_with("config.json:2:17: ") && message.contains("no comments")));
    Ok(())
}
