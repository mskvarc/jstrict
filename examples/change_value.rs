//! How do I change a setting and leave the rest of a file alone?
//!
//! You need this when a program edits a file that a person also edits. Every other member keeps its place and every
//! number its spelling.
//!
//! A `Value` doesn't store whitespace or the escapes of a string. Write it with the layout that the file already has, or
//! every line changes.
//!
//! `insert` adds a member if none has the key. `get_required_mut` returns an error instead, so a wrong key can't add a
//! setting that nobody reads.

use jstrict::{Error, Format, Value};

/// The layout of the file, with four spaces for each level.
const LAYOUT: Format = Format::pretty().indent_spaces(4);

fn main() -> Result<(), Error> {
    let file = r#"{
    "name": "shop",
    "server": {
        "host": "localhost",
        "port": 8080
    },
    "rate": 0.250
}"#;
    let mut settings = Value::parse(file)?;
    assert_eq!(settings.format(&LAYOUT).to_string(), file);

    *settings.get_required_mut("server")?.get_required_mut("port")? = 9090.into();
    assert_eq!(settings.format(&LAYOUT).to_string(), file.replace("8080", "9090"));

    // The key is wrong, so nothing changes.
    let error = settings.get_required_mut("server")?.get_required_mut("prot").err();
    assert_eq!(error.map(|error| error.to_string()).as_deref(), Some(r#"missing key "prot""#));
    Ok(())
}
