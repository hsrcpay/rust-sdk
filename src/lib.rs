//! Official Rust SDK for [HSRCPay](https://hsrcpay.com), the payment orchestration platform.
//!
//! The SDK wraps the v1 REST API with typed requests and responses, retries the calls that are safe to repeat
//! and maps every failure to one [`Error`] type.
//!
//! # Quick start
//!
//! ```no_run
//! # async fn run() -> Result<(), hsrcpay::Error> {
//! let client = hsrcpay::Client::new(std::env::var("HSRCPAY_API_KEY").unwrap_or_default())?;
//!
//! use hsrcpay::Currency;
//! use hsrcpay::payments::{Card, ConfirmPayment, CreatePayment, PaymentMethodInput};
//!
//! let payment = client.payments().create(CreatePayment::new().amount(2500).currency(Currency::Usd)).await?;
//!
//! let card = Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "123");
//! let confirmed = client
//!     .payments()
//!     .confirm(&payment.id, ConfirmPayment::new(PaymentMethodInput::card(card)))
//!     .idempotency_key(format!("confirm-{}", payment.id))
//!     .await?;
//! println!("{} is {}", confirmed.payment.id, confirmed.payment.status);
//! # Ok(())
//! # }
//! ```
//!
//! # Keys and modes
//!
//! [`Client`] takes a secret key (`sk_...`) and belongs on your server. [`PublicClient`] takes a publishable
//! key (`pk_...`) and only runs the hosted checkout flow. A key that contains `_test_` works in the sandbox;
//! there is no separate environment option.
//!
//! # Calls
//!
//! Every method returns a [`Call`]. Await it to send the request, or adjust that one call first:
//!
//! ```no_run
//! # async fn run(client: hsrcpay::Client) -> Result<(), hsrcpay::Error> {
//! use std::time::Duration;
//!
//! let refund = client.refunds().retrieve("re_test_123").timeout(Duration::from_secs(5)).max_retries(0).await?;
//! # Ok(())
//! # }
//! ```
//!
//! Amounts are integers in minor units (`2500` is 25.00). Timestamps are ISO 8601 strings.
//!
//! # Retries
//!
//! A call that fails on the network, times out or is answered with `429`, `502`, `503` or `504` is sent again,
//! up to [`ClientBuilder::max_retries`] times, when repeating it cannot have a second effect: every `GET`,
//! `PUT` and `DELETE` (except saving a routing policy, which writes a new version each time). A `POST` or
//! `PATCH` is sent once. The exception is `payments().confirm(..)`: the API honors an idempotency key there, so
//! with [`Call::idempotency_key`] it is repeated too and the payer is never charged twice.
//!
//! # Webhooks
//!
//! [`webhooks::construct_event`] checks the signature of a delivery and parses it; see the [`webhooks`] module.
//!
//! # Errors
//!
//! ```no_run
//! # async fn run(client: hsrcpay::Client) -> Result<(), hsrcpay::Error> {
//! use hsrcpay::ErrorKind;
//!
//! match client.refunds().retrieve("re_test_123").await {
//!     Ok(refund) => println!("{}", refund.status),
//!     Err(error) if error.kind() == ErrorKind::NotFound => println!("no such refund"),
//!     Err(error) if error.is_retryable() => println!("try again later: {error}"),
//!     Err(error) => return Err(error),
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Compatibility
//!
//! The API can add fields and enum values at any time. Response structs ignore fields they do not know, and
//! enums keep an unknown value in their `Unknown` variant, so a running integration keeps working.
//!
//! # TLS
//!
//! The default feature `rustls` uses rustls. Turn default features off and enable `native-tls` to use the
//! TLS library of the platform instead.

#[cfg(not(any(feature = "rustls", feature = "native-tls")))]
compile_error!("hsrcpay needs a TLS backend: enable the `rustls` (default) or the `native-tls` feature");

#[macro_use]
mod macros;

mod client;
mod error;
mod http;
mod key;
mod resources;
mod types;

#[cfg(test)]
mod wire_tests;

pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL, PublicClient};
pub use error::{ApiError, Error, ErrorKind};
pub use http::Call;
pub use key::{KeyKind, is_test_key};
pub use resources::*;
pub use types::{Currency, Metadata, Page};

/// Version of this SDK, as sent in the `User-Agent` header (`hsrcpay-rust/<version>`).
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");
