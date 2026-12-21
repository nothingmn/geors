//! The contract's error body: `{"error": {"code", "message"}}`, with the four
//! statuses the wrapper design names.
//!
//! The raw geors routes keep geors' own `{"error": "..."}` body (they are
//! proxied unchanged); everything on `/v1` answers in this shape.

use axum::extract::rejection::QueryRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use serde_json::{Value, json};
use tracing::error;

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    /// 400: the request was wrong — a missing or malformed parameter, an
    /// unknown category, a bad cursor.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "bad_request",
            message: message.into(),
        }
    }

    /// 404: the thing named does not exist in the loaded data.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: message.into(),
        }
    }

    /// 502: the engine could not answer (index error, worker panic).
    pub fn upstream(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            code: "upstream_error",
            message: message.into(),
        }
    }

    /// 503: the service cannot answer yet — no data is loaded, or the query
    /// queue is closed.
    pub fn busy(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "busy",
            message: message.into(),
        }
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// The body, for the `/v1/batch` result list.
    pub fn body(&self) -> Value {
        json!({ "code": self.code, "message": self.message })
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {}: {}",
            self.status.as_u16(),
            self.code,
            self.message
        )
    }
}

impl From<QueryRejection> for ApiError {
    fn from(r: QueryRejection) -> Self {
        Self::bad_request(r.body_text())
    }
}

impl From<geors::Error> for ApiError {
    fn from(e: geors::Error) -> Self {
        match e {
            geors::Error::InvalidRequest(_) | geors::Error::CountryNotLoaded { .. } => {
                Self::bad_request(e.to_string())
            }
            other => {
                error!(error = %other, "index error");
                Self::upstream(format!("the index could not answer: {other}"))
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({
            "error": { "code": self.code, "message": self.message }
        });
        (self.status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_and_codes() {
        assert_eq!(ApiError::bad_request("x").status(), StatusCode::BAD_REQUEST);
        assert_eq!(ApiError::not_found("x").code(), "not_found");
        assert_eq!(ApiError::upstream("x").status(), StatusCode::BAD_GATEWAY);
        assert_eq!(
            ApiError::busy("x").status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            ApiError::not_found("gone").body(),
            json!({"code": "not_found", "message": "gone"})
        );
    }

    #[test]
    fn library_errors_split_into_400_and_502() {
        let bad: ApiError = geors::Error::InvalidRequest("nope".into()).into();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
        let missing: ApiError = geors::Error::CountryNotLoaded {
            requested: "zz".into(),
            loaded: vec!["ca".into()],
        }
        .into();
        assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
        assert!(missing.message().contains("zz"));

        // 502: an import or index failure is the engine's, not the caller's.
        let upstream: ApiError = geors::Error::Import("boom".into()).into();
        assert_eq!(upstream.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(upstream.code(), "upstream_error");
        assert!(upstream.message().contains("boom"));

        let data: ApiError =
            geors::Error::Data(geors_index::IndexError::Format("corrupt".into())).into();
        assert_eq!(data.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(data.code(), "upstream_error");
        assert!(data.message().contains("corrupt"));
    }
}
