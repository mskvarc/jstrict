//! What a client gets when its request is wrong.

use crate::json::Json;
use axum::{
    extract::rejection::BytesRejection,
    http::{StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
};
use jstrict::{Error, ErrorKind};
use serde::Serialize;

/// An error response in the format of RFC 9457, which has a media type of its own.
#[derive(Serialize)]
pub(crate) struct Problem {
    /// The status of the response. It isn't part of the body.
    #[serde(skip)]
    status: StatusCode,
    /// The name of the status, which is what RFC 9457 section 4.2.1 asks for when a problem has no type.
    title: Option<&'static str>,
    /// What's wrong, for a person.
    detail: String,
    /// Where it's wrong, if the error is in the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<Place>,
}

/// A place in the body of the request.
#[derive(Serialize)]
struct Place {
    /// The JSON Pointer of the field, so that a form can mark it.
    pointer: String,
    /// The line, counted from 1.
    line: usize,
    /// The column in characters, counted from 1.
    column: usize,
}

impl Problem {
    /// A problem with the request as a whole.
    pub(crate) fn new(status: StatusCode, detail: impl Into<String>) -> Problem {
        Problem {
            status,
            title: status.canonical_reason(),
            detail: detail.into(),
            at: None,
        }
    }

    /// A problem in the body: 400 if it isn't JSON or breaks a limit, and 422 if it's JSON of the wrong shape.
    ///
    /// The message is safe to send, because it never shows the contents of a string. `{error:#}` leaves the location out,
    /// which has a field of its own here.
    pub(crate) fn in_body(error: &Error, body: &[u8]) -> Problem {
        let status = if error.kind() == ErrorKind::Parse {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        let at = error.location().map(|at| Place {
            pointer: at.path_in(body),
            line: at.line(),
            column: at.column(),
        });
        Problem {
            at,
            ..Problem::new(status, format!("{error:#}"))
        }
    }
}

/// The body didn't arrive, for example because it's longer than the limit of the route.
impl From<BytesRejection> for Problem {
    fn from(rejection: BytesRejection) -> Problem {
        Problem::new(rejection.status(), rejection.body_text())
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        (self.status, [(CONTENT_TYPE, "application/problem+json")], Json(self)).into_response()
    }
}
