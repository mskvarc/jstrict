//! The service, asked without a socket.

use crate::{LONGEST_BODY, app};
use axum::{
    body::{self, Body},
    http::{Request, StatusCode, header::CONTENT_TYPE},
};
use jstrict::{Document, ParseOptions};
use tower::ServiceExt;

/// Sends `body` to `/invoices`, and gives the status, the content type and the body of the response.
async fn send(content_type: &str, body: impl Into<Body>) -> (StatusCode, String, String) {
    let request = Request::post("/invoices").header(CONTENT_TYPE, content_type).body(body.into()).unwrap();
    let response = app().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response.headers()[CONTENT_TYPE].to_str().unwrap().to_owned();
    let body = body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, content_type, String::from_utf8(body.to_vec()).unwrap())
}

/// Sends a body that is refused, and gives the status, and the pointer, the line and the column of what is wrong.
async fn refused(body: &str) -> (StatusCode, String, usize, usize) {
    let (status, content_type, problem) = send("application/json", body.to_owned()).await;
    assert_eq!(content_type, "application/problem+json");
    let problem = Document::parse(problem).unwrap();
    assert_eq!(problem.read_required::<&str>("title").unwrap(), status.canonical_reason().unwrap());
    let at = problem.get_required("at").unwrap();
    (
        status,
        at.read_required("pointer").unwrap(),
        at.read_required("line").unwrap(),
        at.read_required("column").unwrap(),
    )
}

#[tokio::test]
async fn an_invoice_comes_back_with_every_digit_and_every_member() {
    let invoice = r#"{"id":7,"total":1999.90,"meta":{"b":1.0,"a":[2e0,12345678901234567890.5]}}"#;
    let answer = send("application/json; charset=utf-8", invoice).await;
    assert_eq!(answer, (StatusCode::CREATED, "application/json".to_owned(), invoice.to_owned()));
}

#[tokio::test]
async fn a_field_of_another_type_is_named() {
    let body = "{\"id\": 7,\n \"total\": \"1999.90\", \"meta\": null}";
    assert_eq!(refused(body).await, (StatusCode::UNPROCESSABLE_ENTITY, "/total".to_owned(), 2, 11));
}

#[tokio::test]
async fn a_text_that_is_not_json_is_a_bad_request() {
    let body = r#"{"id": 7, "total": 1,}"#;
    assert_eq!(refused(body).await, (StatusCode::BAD_REQUEST, String::new(), 1, 22));
}

#[tokio::test]
async fn a_duplicate_key_is_a_bad_request() {
    let body = r#"{"id": 7, "total": 1, "meta": {"a": 1, "a": 2}}"#;
    assert_eq!(refused(body).await, (StatusCode::BAD_REQUEST, "/meta/a".to_owned(), 1, 40));
}

#[tokio::test]
async fn deep_nesting_is_a_bad_request() {
    let body = format!(r#"{{"id": 7, "total": 1, "meta": {}{}}}"#, "[".repeat(64), "]".repeat(64));
    assert!(ParseOptions::new().max_depth(65).parse_document(&body).is_ok());
    assert_eq!(refused(&body).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_body_that_is_too_long_is_not_read() {
    let (status, content_type, _) = send("application/json", " ".repeat(LONGEST_BODY + 1)).await;
    assert_eq!((status, content_type.as_str()), (StatusCode::PAYLOAD_TOO_LARGE, "application/problem+json"));
}

#[tokio::test]
async fn another_content_type_is_refused() {
    let (status, content_type, _) = send("text/plain", "{}").await;
    assert_eq!(
        (status, content_type.as_str()),
        (StatusCode::UNSUPPORTED_MEDIA_TYPE, "application/problem+json")
    );
}
