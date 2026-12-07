//! The error type of every SDK call, and its classification.

use std::fmt;
use std::time::Duration;

use serde_json::Value;

pub(crate) type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Statuses that can succeed when the same call is repeated unchanged.
pub(crate) const RETRYABLE_STATUS: [u16; 4] = [429, 502, 503, 504];

/// Everything an SDK call can fail with.
///
/// Match on the variant for details, or use [`Error::kind`] and [`Error::is_retryable`] to decide what to do
/// without matching status codes yourself.
///
/// A declined card is **not** an error: `payments().confirm(..)` succeeds and the result says `ok: false`.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The arguments were rejected on the client. Nothing was sent.
    Validation(String),
    /// The API answered with a non-2xx status.
    Api(Box<ApiError>),
    /// No usable response: DNS, socket or TLS failure.
    Connection(BoxError),
    /// An attempt took longer than the timeout.
    Timeout(Duration),
    /// The API answered 2xx, but the body is not what this version of the SDK expects.
    Decode(BoxError),
    /// A webhook signature does not match the payload and secret.
    WebhookSignature,
}

/// A non-2xx answer of the API.
///
/// The API error envelope is `{ success: false, message, error: { code, message, details } }`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ApiError {
    /// HTTP status.
    pub status: u16,
    /// Human-readable message.
    pub message: String,
    /// Numeric `error.code` of the envelope, usually the HTTP status echoed by the server.
    pub code: Option<i64>,
    /// Machine-readable reason, when the API sent one: `error.details.code` of the envelope
    /// (`idempotency_key_in_use`, `payment_outcome_pending`, ...) or the `code` of a bare `{ code }` body
    /// (`immutable_field`, `customer_has_active_subscriptions`, ...).
    pub error_code: Option<String>,
    /// `error.details` of the envelope, when present.
    pub details: Option<Value>,
    /// The whole response body, when it was JSON.
    pub body: Option<Value>,
    /// The `x-request-id` response header. Include it when you contact support.
    pub request_id: Option<String>,
    /// The `Retry-After` response header, sent with `429` and with `503` during planned maintenance.
    pub retry_after: Option<Duration>,
}

/// A stable category for an [`Error`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Arguments rejected on the client before any request was sent.
    Validation,
    /// The API rejected the request as malformed or semantically invalid (400, 422 and other 4xx).
    InvalidRequest,
    /// Missing, invalid or expired API key (401).
    Authentication,
    /// The key is valid but may not do this (403).
    Permission,
    /// The resource does not exist (404).
    NotFound,
    /// The resource state forbids the operation (409).
    Conflict,
    /// Rate limit exceeded (429).
    RateLimited,
    /// The API failed (5xx).
    Server,
    /// No usable response: DNS, socket or TLS.
    Network,
    /// An attempt exceeded the timeout.
    Timeout,
    /// A 2xx body that this version of the SDK cannot read.
    ResponseMismatch,
    /// A webhook signature that does not match.
    WebhookSignature,
    /// Anything else.
    Unknown,
}

impl Error {
    pub(crate) fn validation(message: impl Into<String>) -> Self {
        Error::Validation(message.into())
    }

    pub(crate) fn decode(source: impl Into<BoxError>) -> Self {
        Error::Decode(source.into())
    }

    /// The stable category of this error.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Error::Validation(_) => ErrorKind::Validation,
            Error::Api(api) => api.kind(),
            Error::Connection(_) => ErrorKind::Network,
            Error::Timeout(_) => ErrorKind::Timeout,
            Error::Decode(_) => ErrorKind::ResponseMismatch,
            Error::WebhookSignature => ErrorKind::WebhookSignature,
        }
    }

    /// Whether repeating the same call unchanged can succeed.
    ///
    /// The SDK already retries on its own where that is safe. A `POST` or `PATCH` that failed with a network
    /// error or a timeout may have been processed: read the resource before you send it again.
    pub fn is_retryable(&self) -> bool {
        match self {
            Error::Api(api) => RETRYABLE_STATUS.contains(&api.status),
            Error::Connection(_) | Error::Timeout(_) => true,
            Error::Validation(_) | Error::Decode(_) | Error::WebhookSignature => false,
        }
    }

    /// The API error, when the API answered with a non-2xx status.
    pub fn as_api(&self) -> Option<&ApiError> {
        match self {
            Error::Api(api) => Some(api),
            _ => None,
        }
    }

    /// HTTP status, for API errors.
    pub fn status(&self) -> Option<u16> {
        self.as_api().map(|api| api.status)
    }

    /// Machine-readable reason, when the API sent one. See [`ApiError::error_code`].
    pub fn error_code(&self) -> Option<&str> {
        self.as_api().and_then(|api| api.error_code.as_deref())
    }

    /// The `x-request-id` of the failed request, for API errors.
    pub fn request_id(&self) -> Option<&str> {
        self.as_api().and_then(|api| api.request_id.as_deref())
    }
}

impl ApiError {
    /// The stable category of this status.
    pub fn kind(&self) -> ErrorKind {
        match self.status {
            401 => ErrorKind::Authentication,
            403 => ErrorKind::Permission,
            404 => ErrorKind::NotFound,
            409 => ErrorKind::Conflict,
            429 => ErrorKind::RateLimited,
            500.. => ErrorKind::Server,
            400..=499 => ErrorKind::InvalidRequest,
            _ => ErrorKind::Unknown,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Validation(message) => write!(f, "invalid arguments: {message}"),
            Error::Api(api) => api.fmt(f),
            Error::Connection(source) => write!(f, "connection failed: {source}"),
            Error::Timeout(timeout) => {
                write!(f, "request timed out after {}ms", timeout.as_millis())
            }
            Error::Decode(source) => write!(f, "unexpected response from the API: {source}"),
            Error::WebhookSignature => f.write_str("webhook signature does not match the payload"),
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "API error {}: {}", self.status, self.message)?;
        if let Some(code) = &self.error_code {
            write!(f, " ({code})")?;
        }
        if let Some(request_id) = &self.request_id {
            write!(f, " [request {request_id}]")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Connection(source) | Error::Decode(source) => Some(source.as_ref()),
            Error::Api(api) => Some(api.as_ref()),
            Error::Validation(_) | Error::Timeout(_) | Error::WebhookSignature => None,
        }
    }
}

impl std::error::Error for ApiError {}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        Error::Api(Box::new(error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(status: u16) -> Error {
        ApiError {
            status,
            message: "nope".into(),
            code: Some(i64::from(status)),
            error_code: None,
            details: None,
            body: None,
            request_id: None,
            retry_after: None,
        }
        .into()
    }

    #[test]
    fn classifies_statuses() {
        let cases = [
            (400, ErrorKind::InvalidRequest, false),
            (401, ErrorKind::Authentication, false),
            (403, ErrorKind::Permission, false),
            (404, ErrorKind::NotFound, false),
            (409, ErrorKind::Conflict, false),
            (422, ErrorKind::InvalidRequest, false),
            (423, ErrorKind::InvalidRequest, false),
            (429, ErrorKind::RateLimited, true),
            (500, ErrorKind::Server, false),
            (502, ErrorKind::Server, true),
            (503, ErrorKind::Server, true),
            (504, ErrorKind::Server, true),
            (304, ErrorKind::Unknown, false),
        ];
        for (status, kind, retryable) in cases {
            let error = api(status);
            assert_eq!(error.kind(), kind, "{status}");
            assert_eq!(error.is_retryable(), retryable, "{status}");
            assert_eq!(error.status(), Some(status));
        }
    }

    #[test]
    fn classifies_the_other_variants() {
        let cases = [
            (Error::validation("x"), ErrorKind::Validation, false),
            (Error::Connection("reset".into()), ErrorKind::Network, true),
            (Error::Timeout(Duration::from_secs(1)), ErrorKind::Timeout, true),
            (Error::decode("bad json"), ErrorKind::ResponseMismatch, false),
            (Error::WebhookSignature, ErrorKind::WebhookSignature, false),
        ];
        for (error, kind, retryable) in cases {
            assert_eq!(error.kind(), kind);
            assert_eq!(error.is_retryable(), retryable);
            assert_eq!(error.status(), None);
        }
    }

    #[test]
    fn display_carries_the_code_and_request_id() {
        let error: Error = ApiError {
            status: 409,
            message: "still running".into(),
            code: Some(409),
            error_code: Some("idempotency_key_in_use".into()),
            details: None,
            body: None,
            request_id: Some("req_1".into()),
            retry_after: None,
        }
        .into();
        assert_eq!(error.to_string(), "API error 409: still running (idempotency_key_in_use) [request req_1]");
        assert_eq!(error.error_code(), Some("idempotency_key_in_use"));
        assert_eq!(error.request_id(), Some("req_1"));
    }
}
