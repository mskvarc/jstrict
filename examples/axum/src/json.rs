//! JSON in requests and responses.

use crate::problem::Problem;
use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
    http::{HeaderMap, StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
};
use jstrict::{Error, ParseOptions};
use serde::{Serialize, de::DeserializeOwned};

/// What a client can't send. Two programs can read a duplicate key in two ways, so it's better to refuse it here.
const REQUEST: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64).max_values(10_000);

/// A type that is read from the body of a request, or written as the body of a response.
pub(crate) struct Json<T>(pub(crate) T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = Problem;

    async fn from_request(request: Request, state: &S) -> Result<Json<T>, Problem> {
        if !is_json(request.headers()) {
            return Err(Problem::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, "expected the content type application/json"));
        }
        let body = Bytes::from_request(request, state).await?;
        read(&body).map(Json).map_err(|error| Problem::in_body(&error, &body))
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match jstrict::to_vec(&self.0) {
            Ok(body) => ([(CONTENT_TYPE, "application/json")], body).into_response(),
            // The type holds something that JSON can't, such as a NaN. That's a bug in the service and none of the
            // client's business, so a real service would log the error here.
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}

/// Reads a body into a type. It goes through a document because [`REQUEST`] checks the text first.
fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    let document = REQUEST.parse_document(body)?;
    jstrict::from_value(&document)
}

/// Whether the headers say that the body is JSON. Parameters such as `charset` don't matter.
fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media_type| media_type.trim().eq_ignore_ascii_case("application/json"))
}
