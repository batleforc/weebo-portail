//! Errors of the API, as the browser sees them. A refused read is a `404`,
//! the same as an absent object (RFC 0007 §4.2). Nothing of the request
//! (header, cookie, token) is ever put in a body or a log (threat T16).

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

/// The body of every error.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    /// A stable code: `unauthenticated`, `not_found`, `unavailable`,
    /// `bad_request`, `too_many_requests`, `internal`.
    pub error: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApiError {
    /// No session, or its token is no longer accepted: sign in again.
    Unauthenticated,
    /// Absent, or refused by the apiserver.
    NotFound,
    /// The apiserver does not answer.
    Unavailable,
    BadRequest,
    /// Past a rate limit (« Vérifier le clone », RFC 0009 §4.3).
    TooManyRequests,
    Internal,
}

impl ApiError {
    /// What a relayed apiserver error means for the viewer. Only the code
    /// is logged: a `kube::Error` may carry a URL, never headers, but the
    /// code is all the operator needs.
    pub fn from_kube(err: &kube::Error) -> Self {
        let (verdict, code) = match err {
            kube::Error::Api(status) => (
                match status.code {
                    401 => Self::Unauthenticated,
                    403 | 404 => Self::NotFound,
                    _ => Self::Internal,
                },
                status.code,
            ),
            kube::Error::HyperError(_) | kube::Error::Service(_) => (Self::Unavailable, 0),
            _ => (Self::Internal, 0),
        };
        tracing::info!(apiserver_status = code, verdict = ?verdict, "relayed read refused or failed");
        verdict
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::TooManyRequests => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests"),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        (status, Json(ErrorBody { error })).into_response()
    }
}
