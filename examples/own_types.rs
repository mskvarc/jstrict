//! How do I pass on parts of a message without describing them?
//!
//! You need this when you only look at some of a message. Use `Value` as the type of a field whose content you don't
//! know, or `Box<RawValue>` if it has to stay the same text, for example because it is signed. serde drops a member that
//! has no field at all.
//!
//! Use the functions of `jstrict` for such a type. `serde_json` may round a decimal before `jstrict` sees it, so reading
//! the field returns an error. With `#[serde(flatten)]` the spelling of a number can change, so `1.50` becomes `1.5`.

use jstrict::{Document, Error, NumberBuf, RawValue, Value};
use serde::{Deserialize, Serialize};

/// A message that is passed on.
#[derive(Serialize, Deserialize)]
struct Message {
    /// The number of the message.
    id: u32,
    /// The total, exactly as it's written. An `f64` would turn `1999.90` into `1999.9`.
    total: NumberBuf,
    /// JSON of any shape, which can also be changed.
    meta: Value,
    /// JSON that stays the same text.
    signed: Box<RawValue>,
}

/// What a list of messages shows, borrowed from the document.
#[derive(Deserialize)]
struct Line<'a> {
    /// The number of the message.
    id: u32,
    /// The person who sent it.
    from: &'a str,
}

fn main() -> Result<(), Error> {
    let text = r#"{"id":7,"total":1999.90,"meta":{"b":1.0,"a":[2e0]},"signed":{ "by" : "\u0061" }}"#;
    let mut message: Message = jstrict::from_str(text)?;
    assert_eq!(jstrict::to_string(&message)?, text);

    message.meta = Value::Null;
    assert_eq!(
        jstrict::to_string(&message)?,
        r#"{"id":7,"total":1999.90,"meta":null,"signed":{ "by" : "\u0061" }}"#
    );

    // A type that borrows its strings is read from a document. That also works for a string with an escape.
    let document = Document::parse(r#"{"id": 7, "from": "Zo\u00eb"}"#)?;
    let line: Line = jstrict::from_value(&document)?;
    assert_eq!((line.id, line.from), (7, "Zoë"));
    Ok(())
}
