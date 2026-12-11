//! Webhooks: manage the endpoints that receive events, read their deliveries, and verify incoming deliveries.
//!
//! Every delivery is a `POST` with a JSON body and the [`SIGNATURE_HEADER`] header: `sha256=` followed by the
//! lowercase hex HMAC-SHA256 of the raw body, keyed with the webhook secret. Check it with [`construct_event`]
//! (or [`verify_signature`]) on the exact bytes you received, before any JSON parsing. Answer with a 2xx status
//! and the body `ok`; any other answer counts as a failed attempt and is retried.
//!
//! ```no_run
//! # fn handle(body: &[u8], header: Option<&str>) -> Result<(), hsrcpay::Error> {
//! let secret = std::env::var("HSRCPAY_WEBHOOK_SECRET").unwrap_or_default();
//! let event = hsrcpay::webhooks::construct_event(body, header, &secret)?;
//! if event.event == "payment.succeeded" {
//!     println!("payment {} succeeded", event.metadata.subject_id);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! The scheme has no timestamp, so a delivery can be replayed: deduplicate on the event `id`.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;

use crate::error::Error;
use crate::http::{Call, HttpClient, Request};
use crate::{Client, Page};

/// The header that carries the signature of every delivery.
pub const SIGNATURE_HEADER: &str = "X-Hsrcpay-Signature";

const SIGNATURE_PREFIX: &str = "sha256=";

impl Client {
    /// Webhook endpoints: `list`, `create`, `retrieve`, `update`, `delete`, `secret`, and their `deliveries`.
    pub fn webhooks(&self) -> Webhooks<'_> {
        Webhooks { http: self.http() }
    }
}

/// The webhooks API. Get it with [`Client::webhooks`].
#[derive(Debug, Clone, Copy)]
pub struct Webhooks<'a> {
    http: &'a HttpClient,
}

impl<'a> Webhooks<'a> {
    /// Deliveries of the account's webhooks: `list` and `retrieve`.
    pub fn deliveries(&self) -> WebhookDeliveries<'a> {
        WebhookDeliveries { http: self.http }
    }

    /// Returns every webhook endpoint of the account, as a plain list (not a page). `GET /v1/webhooks`
    pub fn list(&self, params: ListWebhooks) -> Call<Vec<Webhook>> {
        Call::data(self.http, Request::get(&["v1", "webhooks"]).query(&params))
    }

    /// Registers a webhook endpoint. The server generates its signing secret; read it with
    /// [`secret`](Self::secret). `POST /v1/webhooks`
    pub fn create(&self, params: CreateWebhook) -> Call<Webhook> {
        let request =
            Request::post(&["v1", "webhooks"]).query_param("account_id", params.account_id.as_deref()).json(&params);
        Call::data(self.http, request)
    }

    /// Returns one webhook endpoint. `GET /v1/webhooks/{id}`
    pub fn retrieve(&self, webhook_id: &str) -> Call<Webhook> {
        Call::data(self.http, Request::get(&["v1", "webhooks", webhook_id]))
    }

    /// Changes the URL, the events or the signing secret of a webhook. Fields left out keep their value; a new
    /// `endpoint` or `secret` applies from the next delivery. `PUT /v1/webhooks/{id}`
    pub fn update(&self, webhook_id: &str, params: UpdateWebhook) -> Call<Webhook> {
        let request = Request::put(&["v1", "webhooks", webhook_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Deletes a webhook endpoint. Pending deliveries may be cancelled. `DELETE /v1/webhooks/{id}`
    pub fn delete(&self, webhook_id: &str) -> Call<()> {
        Call::empty(self.http, Request::delete(&["v1", "webhooks", webhook_id]))
    }

    /// Returns the raw signing secret of a webhook. Store it like a password and never log it.
    /// `GET /v1/webhooks/{id}/secret`
    pub fn secret(&self, webhook_id: &str) -> Call<WebhookSecret> {
        Call::data(self.http, Request::get(&["v1", "webhooks", webhook_id, "secret"]))
    }
}

/// The webhook deliveries API. Get it with [`Webhooks::deliveries`].
#[derive(Debug, Clone, Copy)]
pub struct WebhookDeliveries<'a> {
    http: &'a HttpClient,
}

impl WebhookDeliveries<'_> {
    /// Returns one page of deliveries, newest first, each with its attempts and its webhook.
    /// `GET /v1/webhooks/deliveries`
    pub fn list(&self, params: ListWebhookDeliveries) -> Call<Page<WebhookDelivery>> {
        Call::page(self.http, Request::get(&["v1", "webhooks", "deliveries"]).query(&params))
    }

    /// Returns one delivery with its attempts and its webhook. `GET /v1/webhooks/deliveries/{id}`
    pub fn retrieve(&self, delivery_id: &str) -> Call<WebhookDelivery> {
        Call::data(self.http, Request::get(&["v1", "webhooks", "deliveries", delivery_id]))
    }
}

/// A webhook endpoint of an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Webhook {
    /// Webhook id.
    pub id: String,
    /// Account the webhook belongs to.
    pub account_id: String,
    /// HTTPS URL that receives the signed deliveries.
    pub endpoint: String,
    /// Event types delivered to the endpoint.
    #[serde(default)]
    pub enabled_events: Vec<String>,
    /// The signing secret, masked: only its first and last few characters are shown. Read the raw value with
    /// `webhooks().secret(..)`.
    pub secret: String,
    /// When the webhook was created, ISO 8601.
    pub created_at: String,
    /// When the webhook last changed, ISO 8601.
    pub updated_at: String,
}

/// The raw signing secret of a webhook. Its `Debug` output hides the secret.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WebhookSecret {
    /// Webhook id.
    pub webhook_id: String,
    /// The raw signing secret. Pass it to [`construct_event`] and [`verify_signature`].
    pub secret: String,
}

impl fmt::Debug for WebhookSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookSecret").field("webhook_id", &self.webhook_id).field("secret", &"***").finish()
    }
}

string_enum! {
    /// State of a webhook delivery.
    pub enum WebhookDeliveryStatus {
        /// Waiting for its first or next attempt.
        Pending = "PENDING",
        /// An attempt is running.
        Processing = "PROCESSING",
        /// The endpoint answered 2xx with the body `ok`.
        Succeeded = "SUCCEEDED",
        /// Every attempt failed; no retry is left.
        Failed = "FAILED",
    }
}

string_enum! {
    /// Result of one delivery attempt.
    pub enum WebhookDeliveryAttemptStatus {
        /// The attempt has not finished.
        Pending = "PENDING",
        /// The endpoint accepted the delivery.
        Succeeded = "SUCCEEDED",
        /// The endpoint refused the delivery or could not be reached.
        Failed = "FAILED",
    }
}

/// One event sent to one webhook, with its retries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WebhookDelivery {
    /// Delivery id.
    pub id: String,
    /// Webhook the event was sent to.
    pub webhook_id: String,
    /// The event id, the same as `id` in the delivered body.
    #[serde(default)]
    pub event_id: Option<String>,
    /// Event type, for example `payment.succeeded`.
    pub event_type: String,
    /// State of the delivery.
    pub status: WebhookDeliveryStatus,
    /// Number of attempts made so far.
    pub attempts: u32,
    /// When the next attempt is due, ISO 8601. `None` when no retry is scheduled.
    #[serde(default)]
    pub next_retry_at: Option<String>,
    /// When the delivery was created, ISO 8601.
    pub created_at: String,
    /// When the delivery last changed, ISO 8601.
    pub updated_at: String,
    /// The attempts, newest first. Present on `retrieve` and on each delivery of `list`.
    #[serde(default)]
    pub delivery_attempts: Option<Vec<WebhookDeliveryAttempt>>,
    /// The webhook of the delivery. Present on `retrieve` and on each delivery of `list`.
    #[serde(default)]
    pub webhook: Option<Webhook>,
}

/// One attempt to deliver an event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WebhookDeliveryAttempt {
    /// Attempt id.
    pub id: String,
    /// Delivery the attempt belongs to.
    pub delivery_id: String,
    /// Result of the attempt.
    pub status: WebhookDeliveryAttemptStatus,
    /// HTTP status the endpoint answered with. `None` when it could not be reached.
    #[serde(default)]
    pub response_code: Option<i64>,
    /// Body the endpoint answered with.
    #[serde(default)]
    pub response_body: Option<Value>,
    /// Length of the response body in bytes.
    #[serde(default)]
    pub response_body_length: Option<i64>,
    /// Why the attempt failed.
    #[serde(default)]
    pub fail_reason: Option<String>,
    /// When the attempt started, ISO 8601.
    pub created_at: String,
    /// When the attempt last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// Filters of `webhooks().list(..)`.
    pub struct ListWebhooks {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `webhooks().create(..)`.
    pub struct CreateWebhook {
        required {
            /// HTTPS URL that receives the signed deliveries.
            endpoint: String,
            /// Event types to deliver, for example `payment.succeeded`. An empty list delivers nothing.
            enabled_events: Vec<String>,
        }
        query {
            /// Owning account. Defaults to the account of the API key.
            account_id: String,
        }
    }
}

/// Parameters of `webhooks().update(..)`. Fields left unset keep their value.
///
/// Its `Debug` output hides `secret`.
#[derive(Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct UpdateWebhook {
    /// New HTTPS URL of the endpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// New list of event types to deliver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_events: Option<Vec<String>>,
    /// New signing secret. Deliveries after the change are signed with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

impl UpdateWebhook {
    /// Starts with every field unset.
    pub fn new() -> Self {
        Self::default()
    }

    /// New HTTPS URL of the endpoint.
    pub fn endpoint(mut self, value: impl Into<String>) -> Self {
        self.endpoint = Some(value.into());
        self
    }

    /// New list of event types to deliver.
    pub fn enabled_events(mut self, value: impl Into<Vec<String>>) -> Self {
        self.enabled_events = Some(value.into());
        self
    }

    /// New signing secret. Deliveries after the change are signed with it.
    pub fn secret(mut self, value: impl Into<String>) -> Self {
        self.secret = Some(value.into());
        self
    }
}

impl fmt::Debug for UpdateWebhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateWebhook")
            .field("endpoint", &self.endpoint)
            .field("enabled_events", &self.enabled_events)
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .finish()
    }
}

params! {
    /// Filters of `webhooks().deliveries().list(..)`.
    pub struct ListWebhookDeliveries {
        /// Page number, starting at 1.
        page: u32,
        /// Page size. The API default is 20.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Only deliveries of this webhook.
        webhook_id: String,
    }
}

/// The body of a webhook delivery.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookEvent {
    /// Event id. Stable across retries: use it to ignore duplicates.
    pub id: String,
    /// Event type, for example `payment.succeeded`.
    pub event: String,
    /// The account and the resource the event is about.
    pub metadata: WebhookEventMetadata,
    /// When the event happened, ISO 8601.
    pub created_at: String,
    /// Whether the event comes from the sandbox.
    #[serde(default)]
    pub sandbox_mode: bool,
    /// The resource the event is about.
    pub data: WebhookEventData,
}

/// The account and the resource an event is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WebhookEventMetadata {
    /// Account the event belongs to.
    pub account_id: String,
    /// Id of the resource, for example a payment id.
    pub subject_id: String,
    /// Type of the resource, for example `payment`.
    pub subject_type: String,
}

/// The payload of an event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WebhookEventData {
    /// The resource as it was when the event happened. Its `object` field names the type (`payment`, `charge`,
    /// `checkout_session`, `refund`, `payment_method`). Amounts in it are decimal strings of minor units.
    pub object: Value,
}

/// Checks the [`SIGNATURE_HEADER`] value of a delivery against the raw body and the webhook secret.
///
/// `payload` must be the body exactly as received: parsing and re-serializing the JSON changes the bytes. Returns
/// `Ok(false)` when the header is missing or does not match. The comparison runs in constant time. Fails with
/// [`Error::Validation`] when `secret` is empty.
pub fn verify_signature(payload: &[u8], signature: Option<&str>, secret: &str) -> Result<bool, Error> {
    if secret.is_empty() {
        return Err(Error::validation("the webhook secret is empty"));
    }
    let Some(signature) = signature else {
        return Ok(false);
    };
    let Some(hex) = signature.trim().strip_prefix(SIGNATURE_PREFIX) else {
        return Ok(false);
    };
    let Some(expected) = decode_lowercase_hex(hex) else {
        return Ok(false);
    };
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .map_err(|_| Error::validation("the webhook secret cannot be used as an HMAC key"))?;
    mac.update(payload);
    Ok(mac.verify_slice(&expected).is_ok())
}

/// Verifies the signature of a delivery, then parses its body into a [`WebhookEvent`].
///
/// Fails with [`Error::WebhookSignature`] when the header is missing or does not match, [`Error::Decode`] when
/// the body is not an event envelope and [`Error::Validation`] when `secret` is empty.
pub fn construct_event(payload: &[u8], signature: Option<&str>, secret: &str) -> Result<WebhookEvent, Error> {
    if !verify_signature(payload, signature, secret)? {
        return Err(Error::WebhookSignature);
    }
    serde_json::from_slice(payload).map_err(Error::decode)
}

/// Decodes lowercase hex, as the API sends it. Anything else (odd length, uppercase, other characters) is `None`.
fn decode_lowercase_hex(hex: &str) -> Option<Vec<u8>> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }
    let bytes = hex.as_bytes();
    if bytes.is_empty() || bytes.len() % 2 != 0 {
        return None;
    }
    bytes.chunks_exact(2).map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?)).collect()
}
