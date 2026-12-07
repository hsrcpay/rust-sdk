//! Transactions: the full context of one payment, read by payment id.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Client;
use crate::http::{Call, HttpClient, Request};
use crate::payments::Payment;

impl Client {
    /// Transactions: `retrieve`.
    pub fn transactions(&self) -> Transactions<'_> {
        Transactions { http: self.http() }
    }
}

/// The transactions API. Get it with [`Client::transactions`].
#[derive(Debug, Clone, Copy)]
pub struct Transactions<'a> {
    http: &'a HttpClient,
}

impl Transactions<'_> {
    /// Returns a payment with the payment methods, provider configs and providers its attempts used.
    /// `GET /v1/transactions/{id}`
    ///
    /// The id is a payment id: there is no separate transaction object or id.
    pub fn retrieve(&self, payment_id: &str) -> Call<Transaction> {
        Call::data(self.http, Request::get(&["v1", "transactions", payment_id]))
    }
}

/// A payment and everything its charge attempts used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Transaction {
    /// The payment.
    pub payment: Payment,
    /// Payment methods used by the attempts.
    #[serde(default)]
    pub payment_methods: Vec<Value>,
    /// Provider configs used by the attempts.
    #[serde(default)]
    pub payment_provider_configs: Vec<TransactionProviderConfig>,
    /// Providers used by the attempts.
    #[serde(default)]
    pub payment_providers: Vec<TransactionProvider>,
}

/// A provider config as a transaction shows it: identity and state, never credentials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TransactionProviderConfig {
    /// Provider config id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Name of the config.
    pub name: String,
    /// Provider, for example `stripe`.
    pub provider_identifier: String,
    /// Status of the config.
    pub status: String,
    /// Whether the config was deleted.
    #[serde(default)]
    pub deleted: bool,
    /// When the config was created, ISO 8601.
    pub created_at: String,
    /// When the config last changed, ISO 8601.
    pub updated_at: String,
}

/// A payment provider used by a transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TransactionProvider {
    /// Provider identifier, for example `stripe`.
    pub identifier: String,
    /// Display name.
    pub name: String,
}
