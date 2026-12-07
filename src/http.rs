//! The HTTP layer: one request description, the retry loop, and the mapping of replies to results.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::future::{Future, IntoFuture};
use std::hash::{BuildHasher, Hasher};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{ApiError, Error, RETRYABLE_STATUS};
use crate::types::Page;

/// Longest wait between two attempts. A longer `Retry-After` is not waited for; the error is returned instead.
const MAX_BACKOFF: Duration = Duration::from_secs(8);
const MAX_IDEMPOTENCY_KEY_LENGTH: usize = 255;
/// How much of a non-JSON error body ends up in the error message.
const MAX_ERROR_SNIPPET: usize = 200;

/// Everything except the characters `encodeURIComponent` leaves alone in a path segment.
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }

    fn to_reqwest(self) -> reqwest::Method {
        match self {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Patch => reqwest::Method::PATCH,
            Method::Delete => reqwest::Method::DELETE,
        }
    }

    /// Repeating these never changes the outcome beyond the first success (RFC 9110).
    fn is_safe_to_repeat(self) -> bool {
        matches!(self, Method::Get | Method::Put | Method::Delete)
    }
}

/// One API request. Building never fails: the first problem is kept and returned when the call is awaited.
pub(crate) struct Request {
    method: Method,
    path: String,
    query: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    honors_idempotency_key: bool,
    send_once: bool,
    error: Option<Error>,
}

impl Request {
    /// `segments` are the path segments, for example `["v1", "payments", id, "confirm"]`. Each one is trimmed,
    /// must not be empty and is percent-encoded, so ids can never change the route.
    pub(crate) fn new(method: Method, segments: &[&str]) -> Self {
        let mut path = String::new();
        let mut error = None;
        for segment in segments {
            let segment = segment.trim();
            if segment.is_empty() && error.is_none() {
                error = Some(Error::validation("an id argument is empty"));
            }
            path.push('/');
            path.extend(utf8_percent_encode(segment, PATH_SEGMENT));
        }
        Request { method, path, query: Vec::new(), body: None, honors_idempotency_key: false, send_once: false, error }
    }

    pub(crate) fn get(segments: &[&str]) -> Self {
        Self::new(Method::Get, segments)
    }

    pub(crate) fn post(segments: &[&str]) -> Self {
        Self::new(Method::Post, segments)
    }

    pub(crate) fn put(segments: &[&str]) -> Self {
        Self::new(Method::Put, segments)
    }

    pub(crate) fn patch(segments: &[&str]) -> Self {
        Self::new(Method::Patch, segments)
    }

    pub(crate) fn delete(segments: &[&str]) -> Self {
        Self::new(Method::Delete, segments)
    }

    /// Adds every field of `params` as a query parameter. `params` must serialize to a flat object.
    ///
    /// Absent values and `false` are left out: the API reads query flags with JavaScript truthiness, so the
    /// string "false" would count as true. Every flag defaults to off, so leaving it out is how to say false.
    pub(crate) fn query<T: Serialize + ?Sized>(mut self, params: &T) -> Self {
        let fields = match serde_json::to_value(params) {
            Ok(Value::Object(fields)) => fields,
            Ok(Value::Null) => return self,
            Ok(_) => return self.fail(Error::validation("query parameters must be an object")),
            Err(error) => {
                return self.fail(Error::validation(format!("query parameters: {error}")));
            }
        };
        for (key, value) in fields {
            let value = match value {
                Value::Null | Value::Bool(false) => continue,
                Value::Bool(true) => "true".to_owned(),
                Value::Number(number) => number.to_string(),
                Value::String(text) => text,
                Value::Array(_) | Value::Object(_) => {
                    return self.fail(Error::validation(format!("query parameter `{key}` must be a plain value")));
                }
            };
            self.query.push((key, value));
        }
        self
    }

    /// Adds one query parameter when it has a value.
    pub(crate) fn query_param(mut self, key: &str, value: Option<&str>) -> Self {
        if let Some(value) = value {
            self.query.push((key.to_owned(), value.to_owned()));
        }
        self
    }

    /// Sets the JSON body.
    pub(crate) fn json<T: Serialize + ?Sized>(mut self, body: &T) -> Self {
        match serde_json::to_vec(body) {
            Ok(bytes) => self.body = Some(bytes),
            Err(error) => return self.fail(Error::validation(format!("request body: {error}"))),
        }
        self
    }

    /// Marks an endpoint on which the API honors `Idempotency-Key`. Only there does a key make a `POST` or
    /// `PATCH` safe to repeat; every other endpoint ignores the header.
    pub(crate) fn honors_idempotency_key(mut self) -> Self {
        self.honors_idempotency_key = true;
        self
    }

    /// Marks a `PUT` or `DELETE` that is not safe to repeat after all, because every call has a new effect
    /// (saving a routing policy writes a new version each time). It is then sent once, like a `POST`.
    pub(crate) fn send_once(mut self) -> Self {
        self.send_once = true;
        self
    }

    fn fail(mut self, error: Error) -> Self {
        self.error.get_or_insert(error);
        self
    }
}

#[derive(Default)]
struct CallOptions {
    timeout: Option<Duration>,
    max_retries: Option<u32>,
    idempotency_key: Option<String>,
}

pub(crate) struct Config {
    pub(crate) api_key: String,
    pub(crate) base_url: String,
    pub(crate) timeout: Duration,
    pub(crate) max_retries: u32,
    pub(crate) retry_delay: Duration,
}

struct Inner {
    http: reqwest::Client,
    authorization: reqwest::header::HeaderValue,
    config: Config,
}

/// Cheap to clone: every clone shares one connection pool.
///
/// Public only so that sealed traits can name it; the module is private, so it is not part of the API.
#[derive(Clone)]
pub struct HttpClient {
    inner: Arc<Inner>,
}

struct Reply {
    status: u16,
    reason: Option<&'static str>,
    request_id: Option<String>,
    retry_after: Option<Duration>,
    body: Vec<u8>,
}

impl HttpClient {
    pub(crate) fn new(config: Config) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("hsrcpay-rust/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| Error::Connection(describe(&error).into()))?;
        let mut authorization = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", config.api_key))
            .map_err(|_| Error::validation("api_key contains characters that are not allowed in an API key"))?;
        authorization.set_sensitive(true);
        Ok(HttpClient { inner: Arc::new(Inner { http, authorization, config }) })
    }

    pub(crate) fn api_key(&self) -> &str {
        &self.inner.config.api_key
    }

    pub(crate) fn base_url(&self) -> &str {
        &self.inner.config.base_url
    }

    async fn send(&self, request: Request, options: CallOptions) -> Result<Vec<u8>, Error> {
        if let Some(error) = request.error {
            return Err(error);
        }
        if let Some(key) = &options.idempotency_key {
            validate_idempotency_key(key)?;
        }

        let config = &self.inner.config;
        let url = format!("{}{}", config.base_url, request.path);
        let timeout = options.timeout.unwrap_or(config.timeout);
        let can_retry = !request.send_once
            && (request.method.is_safe_to_repeat()
                || (request.honors_idempotency_key && options.idempotency_key.is_some()));
        let max_retries = if can_retry { options.max_retries.unwrap_or(config.max_retries) } else { 0 };

        let mut attempt: u32 = 0;
        loop {
            let wait = match self.attempt(&url, &request, &options, timeout).await {
                Ok(reply) => {
                    let retry = RETRYABLE_STATUS.contains(&reply.status) && attempt < max_retries;
                    match reply.retry_after {
                        // The server asked for more patience than a retry loop should have: report it instead.
                        Some(retry_after) if retry_after > MAX_BACKOFF => return finish(reply),
                        Some(retry_after) if retry => retry_after,
                        None if retry => backoff(config.retry_delay, attempt),
                        _ => return finish(reply),
                    }
                }
                Err(failure) if attempt >= max_retries => return Err(failure),
                Err(_) => backoff(config.retry_delay, attempt),
            };
            tokio::time::sleep(wait).await;
            attempt += 1;
        }
    }

    async fn attempt(
        &self,
        url: &str,
        request: &Request,
        options: &CallOptions,
        timeout: Duration,
    ) -> Result<Reply, Error> {
        let mut builder = self
            .inner
            .http
            .request(request.method.to_reqwest(), url)
            .timeout(timeout)
            .header(reqwest::header::AUTHORIZATION, self.inner.authorization.clone())
            .header(reqwest::header::ACCEPT, "application/json");
        if !request.query.is_empty() {
            builder = builder.query(&request.query);
        }
        if let Some(body) = &request.body {
            builder = builder.header(reqwest::header::CONTENT_TYPE, "application/json").body(body.clone());
        }
        if let Some(key) = &options.idempotency_key {
            builder = builder.header("Idempotency-Key", key);
        }

        let failure = |error: reqwest::Error| {
            if error.is_timeout() { Error::Timeout(timeout) } else { Error::Connection(describe(&error).into()) }
        };

        let response = builder.send().await.map_err(failure)?;
        let status = response.status();
        let header = |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
        let request_id = header("x-request-id");
        let retry_after = header("retry-after").and_then(|value| parse_retry_after(&value));
        let body = response.bytes().await.map_err(failure)?.to_vec();

        Ok(Reply { status: status.as_u16(), reason: status.canonical_reason(), request_id, retry_after, body })
    }
}

/// The key is sent as a header, 1 to 255 characters.
fn validate_idempotency_key(key: &str) -> Result<(), Error> {
    if key.is_empty() || key.chars().count() > MAX_IDEMPOTENCY_KEY_LENGTH {
        return Err(Error::validation("idempotency_key must be 1 to 255 characters"));
    }
    if !key.bytes().all(|byte| byte.is_ascii_graphic() || byte == b' ') || key.trim() != key {
        return Err(Error::validation("idempotency_key must be printable ASCII without leading or trailing spaces"));
    }
    Ok(())
}

/// `Retry-After` in seconds. The API never sends the HTTP-date form.
fn parse_retry_after(value: &str) -> Option<Duration> {
    let seconds: f64 = value.trim().parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f64(seconds))
}

/// `retry_delay * 2^attempt` plus up to one `retry_delay` of jitter, capped.
fn backoff(retry_delay: Duration, attempt: u32) -> Duration {
    let exponential = retry_delay.saturating_mul(2u32.saturating_pow(attempt));
    // A fresh `RandomState` is seeded randomly, which is all the jitter needs.
    let random = RandomState::new().build_hasher().finish() % 1000;
    let jitter = retry_delay.mul_f64(random as f64 / 1000.0);
    exponential.saturating_add(jitter).min(MAX_BACKOFF)
}

/// The error and its causes on one line. The request never carries the key in its URL, so this is safe to show.
fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

fn finish(reply: Reply) -> Result<Vec<u8>, Error> {
    if (200..300).contains(&reply.status) {
        return Ok(reply.body);
    }
    Err(api_error(reply).into())
}

fn api_error(reply: Reply) -> ApiError {
    let fallback = || reply.reason.unwrap_or("Request failed").to_owned();
    let body: Option<Value> = serde_json::from_slice(&reply.body).ok();

    let Some(body) = body else {
        let text = String::from_utf8_lossy(&reply.body);
        let snippet: String = text.trim().chars().take(MAX_ERROR_SNIPPET).collect();
        return ApiError {
            status: reply.status,
            message: if snippet.is_empty() { fallback() } else { snippet },
            code: None,
            error_code: None,
            details: None,
            body: None,
            request_id: reply.request_id,
            retry_after: reply.retry_after,
        };
    };

    let text = |value: Option<&Value>| value.and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
    // `error` is an object in the standard envelope, and a plain string on an unexpected 500.
    let envelope = body.get("error").filter(|error| error.is_object());
    let details = envelope.and_then(|error| error.get("details")).filter(|details| !details.is_null());
    // A few endpoints refuse with a bare `{ code, field? }` body instead of the envelope.
    let bare_code = text(body.get("code"));
    let field = text(body.get("field"));

    let error_code = bare_code.clone().or_else(|| text(details.and_then(|details| details.get("code"))));
    let message = text(envelope.and_then(|error| error.get("message")))
        .or_else(|| text(body.get("message")))
        .or_else(|| text(body.get("error")))
        .or_else(|| error_code.clone())
        .unwrap_or_else(fallback);
    let details = details.cloned().or_else(|| field.map(|field| serde_json::json!({ "field": field })));

    ApiError {
        status: reply.status,
        message,
        code: envelope.and_then(|error| error.get("code")).and_then(Value::as_i64),
        error_code,
        details,
        request_id: reply.request_id,
        retry_after: reply.retry_after,
        body: Some(body),
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

fn decode_data<T: DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    serde_json::from_slice::<Envelope<T>>(body).map(|envelope| envelope.data).map_err(Error::decode)
}

fn decode_page<T: DeserializeOwned>(body: &[u8]) -> Result<Page<T>, Error> {
    serde_json::from_slice(body).map_err(Error::decode)
}

fn decode_empty(_body: &[u8]) -> Result<(), Error> {
    Ok(())
}

/// An API call that has not been sent yet. `.await` it to send it.
///
/// The methods on this type override the client settings for this one call:
///
/// ```no_run
/// # async fn run(client: hsrcpay::Client) -> Result<(), hsrcpay::Error> {
/// use std::time::Duration;
///
/// let refund = client
///     .refunds()
///     .retrieve("re_test_123")
///     .timeout(Duration::from_secs(5))
///     .max_retries(0)
///     .await?;
/// # Ok(())
/// # }
/// ```
#[must_use = "a call does nothing until it is awaited"]
pub struct Call<T> {
    http: HttpClient,
    request: Request,
    options: CallOptions,
    decode: fn(&[u8]) -> Result<T, Error>,
}

impl<T> Call<T> {
    /// A call that returns the `data` of the response envelope.
    pub(crate) fn data(http: &HttpClient, request: Request) -> Self
    where
        T: DeserializeOwned,
    {
        Call { http: http.clone(), request, options: CallOptions::default(), decode: decode_data::<T> }
    }

    /// Timeout of each attempt of this call, instead of the client setting.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.options.timeout = Some(timeout);
        self
    }

    /// Retry budget of this call, instead of the client setting. `0` sends the request once.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.options.max_retries = Some(max_retries);
        self
    }

    /// Sends `Idempotency-Key` with this call (1 to 255 characters).
    ///
    /// The API honors the key on `payments().confirm(..)`: repeating the call with the same key on the same
    /// payment returns the first result instead of confirming again, and the SDK then retries that call on
    /// its own. Every other endpoint ignores the header, so the SDK never repeats their `POST` or `PATCH`.
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.options.idempotency_key = Some(key.into());
        self
    }
}

impl<T: DeserializeOwned> Call<Page<T>> {
    /// A call that returns one page of a list endpoint.
    pub(crate) fn page(http: &HttpClient, request: Request) -> Self {
        Call { http: http.clone(), request, options: CallOptions::default(), decode: decode_page::<T> }
    }
}

impl Call<()> {
    /// A call whose response carries nothing worth returning.
    pub(crate) fn empty(http: &HttpClient, request: Request) -> Self {
        Call { http: http.clone(), request, options: CallOptions::default(), decode: decode_empty }
    }
}

impl<T: Send + 'static> IntoFuture for Call<T> {
    type Output = Result<T, Error>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let body = self.http.send(self.request, self.options).await?;
            (self.decode)(&body)
        })
    }
}

// Bodies can hold card data, so only the route is shown.
impl<T> fmt::Debug for Call<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Call")
            .field("method", &self.request.method.as_str())
            .field("path", &self.request.path)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_built_from_encoded_segments() {
        let request = Request::post(&["v1", "payments", " pmt_1 ", "confirm"]);
        assert_eq!(request.path, "/v1/payments/pmt_1/confirm");
        assert!(request.error.is_none());

        let request = Request::get(&["v1", "payments", "../customers?x=1#y z"]);
        assert_eq!(request.path, "/v1/payments/..%2Fcustomers%3Fx%3D1%23y%20z");
    }

    #[test]
    fn an_empty_id_is_rejected_before_sending() {
        for id in ["", "   "] {
            let request = Request::get(&["v1", "payments", id]);
            assert!(matches!(request.error, Some(Error::Validation(_))));
        }
    }

    #[test]
    fn query_leaves_out_absent_values_and_false() {
        #[derive(Serialize)]
        struct Params {
            page: Option<u32>,
            limit: Option<u32>,
            include_charges: bool,
            include_events: bool,
            customer_id: &'static str,
        }
        let request = Request::get(&["v1", "payments"])
            .query(&Params {
                page: Some(2),
                limit: None,
                include_charges: true,
                include_events: false,
                customer_id: "cus_1",
            })
            .query_param("account_id", Some("acc_1"))
            .query_param("skipped", None);
        let mut query = request.query.clone();
        query.sort();
        assert_eq!(
            query,
            [("account_id", "acc_1"), ("customer_id", "cus_1"), ("include_charges", "true"), ("page", "2")]
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
        );
    }

    #[test]
    fn query_rejects_nested_values() {
        let request = Request::get(&["v1", "payments"]).query(&serde_json::json!({ "ids": ["a", "b"] }));
        assert!(matches!(request.error, Some(Error::Validation(_))));
    }

    #[test]
    fn idempotency_keys_are_checked() {
        assert!(validate_idempotency_key("order-1042").is_ok());
        assert!(validate_idempotency_key(&"k".repeat(255)).is_ok());
        for key in [String::new(), "k".repeat(256), " padded".into(), "line\nbreak".into(), "ünicode".into()] {
            assert!(validate_idempotency_key(&key).is_err(), "{key:?}");
        }
    }

    #[test]
    fn retry_after_is_read_as_seconds() {
        assert_eq!(parse_retry_after("1"), Some(Duration::from_secs(1)));
        assert_eq!(parse_retry_after(" 0.5 "), Some(Duration::from_millis(500)));
        assert_eq!(parse_retry_after("-1"), None);
        assert_eq!(parse_retry_after("Wed, 21 Oct 2026 07:28:00 GMT"), None);
    }

    #[test]
    fn backoff_grows_and_is_capped() {
        let delay = Duration::from_millis(500);
        for attempt in 0..3 {
            let wait = backoff(delay, attempt);
            let base = delay * 2u32.pow(attempt);
            assert!(wait >= base && wait < base + delay, "attempt {attempt}: {wait:?}");
        }
        assert_eq!(backoff(delay, 10), MAX_BACKOFF);
        assert_eq!(backoff(delay, u32::MAX), MAX_BACKOFF);
    }

    fn reply(status: u16, body: &str) -> Reply {
        Reply {
            status,
            reason: reqwest::StatusCode::from_u16(status).unwrap().canonical_reason(),
            request_id: Some("req_1".into()),
            retry_after: None,
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn reads_the_standard_error_envelope() {
        let error = api_error(reply(
            409,
            r#"{"message":"outer","success":false,"error":{"code":409,"message":"still running","details":{"code":"idempotency_key_in_use"}}}"#,
        ));
        assert_eq!(error.status, 409);
        assert_eq!(error.message, "still running");
        assert_eq!(error.code, Some(409));
        assert_eq!(error.error_code.as_deref(), Some("idempotency_key_in_use"));
        assert_eq!(error.details, Some(serde_json::json!({ "code": "idempotency_key_in_use" })));
        assert_eq!(error.request_id.as_deref(), Some("req_1"));
        assert!(error.body.is_some());
    }

    #[test]
    fn reads_a_bare_code_body() {
        let error = api_error(reply(400, r#"{"code":"immutable_field","field":"currency"}"#));
        assert_eq!(error.message, "immutable_field");
        assert_eq!(error.error_code.as_deref(), Some("immutable_field"));
        assert_eq!(error.details, Some(serde_json::json!({ "field": "currency" })));
        assert_eq!(error.code, None);
    }

    #[test]
    fn reads_a_plain_string_error() {
        let error = api_error(reply(500, r#"{"message":"Internal error","success":false,"error":"Internal error"}"#));
        assert_eq!(error.message, "Internal error");
        assert_eq!(error.error_code, None);
        assert_eq!(error.details, None);

        let error = api_error(reply(500, r#"{"success":false,"error":"Boom"}"#));
        assert_eq!(error.message, "Boom");
    }

    #[test]
    fn reads_a_body_that_is_not_json() {
        let error = api_error(reply(502, &"<html>".repeat(100)));
        assert_eq!(error.message.chars().count(), MAX_ERROR_SNIPPET);
        assert_eq!(error.body, None);

        let error = api_error(reply(503, ""));
        assert_eq!(error.message, "Service Unavailable");
    }

    #[test]
    fn decodes_the_envelopes() {
        let data: Value = decode_data(br#"{"message":"success","success":true,"data":{"id":"pmt_1"}}"#).unwrap();
        assert_eq!(data["id"], "pmt_1");

        let page: Page<Value> =
            decode_page(br#"{"success":true,"data":[{"id":"a"}],"total":42,"page":1,"limit":20,"pages":3}"#).unwrap();
        assert_eq!((page.data.len(), page.total, page.page, page.limit, page.pages), (1, 42, 1, 20, 3));

        assert!(matches!(decode_data::<Value>(b"not json"), Err(Error::Decode(_))));
        assert!(matches!(decode_data::<Value>(br#"{"success":true}"#), Err(Error::Decode(_))));
    }
}
