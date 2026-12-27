//! An axum service that reads and writes its JSON with jstrict.
//!
//! axum's own `Json` goes through `serde_json`, which rounds a decimal before jstrict sees it, so a [`NumberBuf`] or
//! [`Value`] field refuses every decimal there. The [`Json`] of this example takes its place. It keeps every digit,
//! limits what a client can send, and tells the client which field is wrong.
//!
//! Start it, then send it a good body and a bad one:
//!
//! ```sh
//! cargo run --package jstrict-example-axum
//! curl -i http://127.0.0.1:3000/invoices --json '{"id": 7, "total": 1999.90, "meta": {"b": 1.0, "a": [2e0]}}'
//! curl -i http://127.0.0.1:3000/invoices --json '{"id": 7, "total": "1999.90", "meta": null}'
//! ```
#![expect(clippy::print_stdout, reason = "the example prints its address")]

mod json;
mod problem;
#[cfg(test)]
mod tests;

use crate::json::Json;
use axum::{Router, extract::DefaultBodyLimit, http::StatusCode, routing::post};
use jstrict::{NumberBuf, Value};
use serde::{Deserialize, Serialize};
use std::io;
use tokio::net::TcpListener;

/// The longest body in bytes. Parsed JSON takes more memory than its text, so the text gets a limit too.
const LONGEST_BODY: usize = 64 * 1024;

/// An invoice, as a client sends it and gets it back.
#[derive(Serialize, Deserialize)]
struct Invoice {
    /// The number of the invoice.
    id: u32,
    /// The total, with every digit the client wrote.
    total: NumberBuf,
    /// Whatever else the client wants to keep with the invoice.
    meta: Value,
}

/// Takes an invoice and sends it back. A real service would store it.
async fn create_invoice(Json(invoice): Json<Invoice>) -> (StatusCode, Json<Invoice>) {
    (StatusCode::CREATED, Json(invoice))
}

/// The routes of the service.
fn app() -> Router {
    Router::new()
        .route("/invoices", post(create_invoice))
        .layer(DefaultBodyLimit::max(LONGEST_BODY))
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:3000").await?;
    println!("listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app()).await
}
