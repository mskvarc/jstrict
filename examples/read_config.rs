//! Reads a configuration file into a struct. If there's a mistake, it prints the line and puts a mark under it.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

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
    /// Any labels you like. The file can leave them out.
    #[serde(default)]
    tags: Vec<String>,
}

/// The message for a person: the file, what's wrong, where, and the line itself.
///
/// `{error}` ends with the line and column. `{error:#}` leaves them out, which suits the form `path:line:column: message`
/// that editors understand.
fn report(path: &str, text: &str, error: &Error) -> String {
    let Some(at) = error.location() else {
        return format!("{path}: {error}");
    };
    let line = text.lines().nth(at.line() - 1).unwrap_or_default();
    let mark = " ".repeat(at.column() - 1);
    format!("{path}:{}:{}: {error:#}\n    {line}\n    {mark}^", at.line(), at.column())
}

fn main() {
    let texts = [
        "{\n  \"host\": \"localhost\",\n  \"port\": 8080\n}",
        "{\n  \"host\": \"localhost\",\n  \"port\": 80800\n}",
        "{\n  \"host\": \"localhost\",\n  \"prot\": 8080\n}",
        "{\n  \"host\": \"localhost\"\n  \"port\": 8080\n}",
        "{\n  \"host\": \"localhost\",\n  \"port\": 8080, // the default\n}",
    ];
    for text in texts {
        match jstrict::from_str::<Config>(text) {
            Ok(config) => println!("{}:{} {:?}", config.host, config.port, config.tags),
            Err(error) => println!("{}", report("config.json", text, &error)),
        }
    }
}
