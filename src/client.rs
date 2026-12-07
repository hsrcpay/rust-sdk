//! The clients and their configuration.

use std::fmt;
use std::marker::PhantomData;
use std::time::Duration;

use crate::error::Error;
use crate::http::{Config, HttpClient};
use crate::key::{self, KeyKind};

/// API origin used unless [`ClientBuilder::base_url`] says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.hsrcpay.com";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 2;
const DEFAULT_RETRY_DELAY: Duration = Duration::from_millis(500);

/// Server-side client for a secret key (`sk_live_...` or `sk_test_...`): the full account API.
///
/// A key that contains `_test_` works in the sandbox; there is no separate environment option.
///
/// The client is cheap to clone, and every clone shares one connection pool. Create it once and reuse it.
///
/// ```no_run
/// # async fn run() -> Result<(), hsrcpay::Error> {
/// let client = hsrcpay::Client::new(std::env::var("HSRCPAY_API_KEY").unwrap_or_default())?;
/// let refund = client.refunds().retrieve("re_test_123").await?;
/// println!("{} {}", refund.amount, refund.currency);
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Client {
    http: HttpClient,
}

/// Client for a publishable key (`pk_live_...` or `pk_test_...`), safe to ship in apps you distribute.
///
/// The API limits a publishable key to the hosted checkout flow, so this client exposes exactly that: read a
/// checkout session by its token, set the customer-entered amount, prepare the payment, then read or confirm
/// it. Everything else needs a secret key on your server and [`Client`].
#[derive(Clone)]
pub struct PublicClient {
    http: HttpClient,
}

impl Client {
    /// Creates a client with the default settings.
    ///
    /// Fails with [`Error::Validation`] when the key is empty, is a publishable key or is not an API key.
    pub fn new(api_key: impl AsRef<str>) -> Result<Self, Error> {
        Self::builder(api_key).build()
    }

    /// Starts a client with custom settings.
    pub fn builder(api_key: impl AsRef<str>) -> ClientBuilder<Client> {
        ClientBuilder::new(api_key.as_ref())
    }

    /// Whether this client works in the sandbox, which is the case when its key contains `_test_`.
    pub fn is_test_mode(&self) -> bool {
        key::is_test_key(self.http.api_key())
    }

    pub(crate) fn http(&self) -> &HttpClient {
        &self.http
    }
}

impl PublicClient {
    /// Creates a client with the default settings.
    ///
    /// Fails with [`Error::Validation`] when the key is empty, is a secret key or is not an API key.
    pub fn new(publishable_key: impl AsRef<str>) -> Result<Self, Error> {
        Self::builder(publishable_key).build()
    }

    /// Starts a client with custom settings.
    pub fn builder(publishable_key: impl AsRef<str>) -> ClientBuilder<PublicClient> {
        ClientBuilder::new(publishable_key.as_ref())
    }

    /// Whether this client works in the sandbox, which is the case when its key contains `_test_`.
    pub fn is_test_mode(&self) -> bool {
        key::is_test_key(self.http.api_key())
    }

    pub(crate) fn http(&self) -> &HttpClient {
        &self.http
    }
}

mod sealed {
    use crate::http::HttpClient;
    use crate::key::KeyKind;

    pub trait Built: Sized {
        const KEY_KIND: KeyKind;
        const NAME: &'static str;
        fn from_http(http: HttpClient) -> Self;
    }
}

impl sealed::Built for Client {
    const KEY_KIND: KeyKind = KeyKind::Secret;
    const NAME: &'static str = "Client";
    fn from_http(http: HttpClient) -> Self {
        Client { http }
    }
}

impl sealed::Built for PublicClient {
    const KEY_KIND: KeyKind = KeyKind::Publishable;
    const NAME: &'static str = "PublicClient";
    fn from_http(http: HttpClient) -> Self {
        PublicClient { http }
    }
}

/// Settings of a [`Client`] or [`PublicClient`].
///
/// ```no_run
/// # fn run() -> Result<(), hsrcpay::Error> {
/// use std::time::Duration;
///
/// let client = hsrcpay::Client::builder("sk_test_...")
///     .timeout(Duration::from_secs(10))
///     .max_retries(4)
///     .build()?;
/// # Ok(())
/// # }
/// ```
#[must_use = "a builder does nothing until `build` is called"]
pub struct ClientBuilder<C = Client> {
    api_key: String,
    base_url: String,
    timeout: Duration,
    max_retries: u32,
    retry_delay: Duration,
    client: PhantomData<fn() -> C>,
}

impl<C> ClientBuilder<C> {
    fn new(api_key: &str) -> Self {
        ClientBuilder {
            api_key: api_key.to_owned(),
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: DEFAULT_TIMEOUT,
            max_retries: DEFAULT_MAX_RETRIES,
            retry_delay: DEFAULT_RETRY_DELAY,
            client: PhantomData,
        }
    }

    /// API origin. Paths such as `/v1/payments` are appended. Default: `https://api.hsrcpay.com`.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Timeout of each attempt. Default: 30 seconds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// How many times a failed call is repeated when that is safe. Default: 2. `0` turns retries off.
    ///
    /// An attempt is repeated after a network failure, a timeout or one of the statuses 429, 502, 503 and 504.
    /// `GET`, `PUT` and `DELETE` are always safe to repeat. A `POST` or `PATCH` is only repeated on an endpoint
    /// that honors an idempotency key, and only when the call carries one.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Base delay of the exponential backoff between attempts. Default: 500 milliseconds.
    ///
    /// The wait is `retry_delay * 2^attempt` plus jitter, capped at 8 seconds. A `Retry-After` header on the
    /// reply is honored instead; when it asks for more than 8 seconds the error is returned at once.
    pub fn retry_delay(mut self, retry_delay: Duration) -> Self {
        self.retry_delay = retry_delay;
        self
    }
}

impl<C: sealed::Built> ClientBuilder<C> {
    /// Checks the key and the settings, then builds the client. Nothing is sent.
    pub fn build(self) -> Result<C, Error> {
        let api_key = key::validate(&self.api_key, C::KEY_KIND, C::NAME)?;
        if self.timeout.is_zero() {
            return Err(Error::validation("timeout must be greater than zero"));
        }
        let base_url = normalize_base_url(&self.base_url)?;

        let http = HttpClient::new(Config {
            api_key,
            base_url,
            timeout: self.timeout,
            max_retries: self.max_retries,
            retry_delay: self.retry_delay,
        })?;
        Ok(C::from_http(http))
    }
}

/// An absolute http(s) URL without query or fragment; a trailing slash is dropped.
fn normalize_base_url(base_url: &str) -> Result<String, Error> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| Error::validation("base_url must be an absolute URL such as https://api.hsrcpay.com"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(Error::validation("base_url must start with http:// or https://"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::validation("base_url must not have a query or a fragment"));
    }
    Ok(trimmed.to_owned())
}

/// Shows the key kind and mode, never the key.
fn masked_key(api_key: &str) -> &'static str {
    match (KeyKind::detect(api_key), key::is_test_key(api_key)) {
        (Some(KeyKind::Secret), true) => "sk_test_***",
        (Some(KeyKind::Secret), false) => "sk_live_***",
        (Some(KeyKind::Publishable), true) => "pk_test_***",
        (Some(KeyKind::Publishable), false) => "pk_live_***",
        _ => "***",
    }
}

impl fmt::Debug for HttpClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpClient")
            .field("api_key", &masked_key(self.api_key()))
            .field("base_url", &self.base_url())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("api_key", &masked_key(self.http.api_key()))
            .field("base_url", &self.http.base_url())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for PublicClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicClient")
            .field("api_key", &masked_key(self.http.api_key()))
            .field("base_url", &self.http.base_url())
            .finish_non_exhaustive()
    }
}

impl<C> fmt::Debug for ClientBuilder<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("api_key", &masked_key(self.api_key.trim()))
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .field("retry_delay", &self.retry_delay)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorKind;

    #[test]
    fn builds_with_a_secret_key() {
        let client = Client::new("  sk_test_abc ").unwrap();
        assert!(client.is_test_mode());
        assert_eq!(client.http().base_url(), DEFAULT_BASE_URL);
        assert!(!Client::new("sk_live_abc").unwrap().is_test_mode());
    }

    #[test]
    fn each_client_needs_its_own_kind_of_key() {
        for key in ["", "pk_test_abc", "not-a-key"] {
            assert_eq!(Client::new(key).unwrap_err().kind(), ErrorKind::Validation, "{key:?}");
        }
        for key in ["", "sk_test_abc", "not-a-key"] {
            assert_eq!(PublicClient::new(key).unwrap_err().kind(), ErrorKind::Validation, "{key:?}");
        }
        assert!(PublicClient::new("pk_live_abc").is_ok());
    }

    #[test]
    fn settings_are_checked() {
        let zero_timeout = Client::builder("sk_test_abc").timeout(Duration::ZERO).build();
        assert_eq!(zero_timeout.unwrap_err().kind(), ErrorKind::Validation);

        for base_url in ["", "api.hsrcpay.com", "ftp://api.hsrcpay.com", "https://api.hsrcpay.com?x=1"] {
            let result = Client::builder("sk_test_abc").base_url(base_url).build();
            assert_eq!(result.unwrap_err().kind(), ErrorKind::Validation, "{base_url:?}");
        }

        let client = Client::builder("sk_test_abc").base_url("http://localhost:8080/proxy/").build().unwrap();
        assert_eq!(client.http().base_url(), "http://localhost:8080/proxy");
    }

    #[test]
    fn debug_output_never_shows_the_key() {
        let key = "sk_live_supersecretvalue";
        let client = Client::new(key).unwrap();
        let builder = Client::builder(key);
        for text in [format!("{client:?}"), format!("{builder:?}"), format!("{:?}", client.http())] {
            assert!(!text.contains("supersecretvalue"), "{text}");
            assert!(text.contains("sk_live_***"), "{text}");
        }
    }
}
