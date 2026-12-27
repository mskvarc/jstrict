//! Reads and writes your own types through serde. One has a number that keeps its digits and a part of any shape, and
//! the other borrows its strings.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Document, Error, NumberBuf, Value};
use serde::{Deserialize, Serialize};

/// An invoice that owns its data.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Invoice {
    /// The number of the invoice.
    id: u32,
    /// The total, with every digit as written. An `f64` would round it.
    total: NumberBuf,
    /// When it was paid, if at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    paid_on: Option<String>,
    /// JSON that we pass on without looking at it.
    meta: Value,
}

/// What a list of invoices shows, borrowed from the document.
#[derive(Debug, Deserialize)]
struct Line<'a> {
    /// The number of the invoice.
    id: u32,
    /// The name of the customer.
    customer: &'a str,
}

fn main() -> Result<(), Error> {
    let text = r#"{"id": 7, "customer": "Ada", "total": 1999.90, "meta": {"b": 1.0, "a": [2e0]}}"#;

    let mut invoice: Invoice = jstrict::from_str(text)?;
    invoice.paid_on = Some("2026-12-24".to_owned());
    println!("{}", jstrict::to_string(&invoice)?);

    // A type that borrows its strings needs the document to live as long as it does.
    let doc = Document::parse(text)?;
    let line: Line = jstrict::from_value(&doc)?;
    println!("{} {}", line.id, line.customer);

    // For indented text, convert to a value first.
    println!("{:#}", jstrict::to_value(&invoice)?);

    if let Err(error) = jstrict::from_str::<Invoice>(r#"{"id": 7, "total": "1999.90", "meta": null}"#) {
        println!("{error}");
    }
    Ok(())
}
