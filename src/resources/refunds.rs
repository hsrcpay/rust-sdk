//! Refunds: read the refunds of an account. A refund is created with `payments().refund(..)`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Page};

impl Client {
    /// Refunds: `retrieve` and `list`.
    pub fn refunds(&self) -> Refunds<'_> {
        Refunds { http: self.http() }
    }
}

/// The refunds API. Get it with [`Client::refunds`].
#[derive(Debug, Clone, Copy)]
pub struct Refunds<'a> {
    http: &'a HttpClient,
}

impl Refunds<'_> {
    /// Returns one refund. `GET /v1/refunds/{id}`
    pub fn retrieve(&self, refund_id: &str) -> Call<Refund> {
        Call::data(self.http, Request::get(&["v1", "refunds", refund_id]))
    }

    /// Returns one page of refunds. `GET /v1/refunds`
    pub fn list(&self, params: ListRefunds) -> Call<Page<Refund>> {
        Call::page(self.http, Request::get(&["v1", "refunds"]).query(&params))
    }
}

string_enum! {
    /// Why a payment was refunded.
    pub enum RefundReason {
        /// No specific reason.
        Default = "DEFAULT",
        /// The customer asked for it.
        CustomerRequest = "CUSTOMER_REQUEST",
        /// The goods went back into stock.
        Restock = "RESTOCK",
        /// The payment was fraudulent.
        Fraud = "FRAUD",
        /// Another reason, described in `reason_other`.
        Other = "OTHER",
    }
}

/// Money returned to the payer for a charge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Refund {
    /// Refund id.
    pub id: String,
    /// The charge that was refunded.
    pub charge_id: String,
    /// Status of the refund.
    pub status: String,
    /// Why the payment was refunded.
    pub reason: RefundReason,
    /// Free text given with the reason `OTHER`.
    #[serde(default)]
    pub reason_other: Option<String>,
    /// Metadata given when the refund was made.
    #[serde(default)]
    pub metadata: Value,
    /// Refunded amount in minor units.
    pub amount: i64,
    /// Currency of the amount.
    pub currency: Currency,
    /// Crypto refunds: where the funds were sent.
    #[serde(default)]
    pub destination: Option<RefundDestination>,
    /// Crypto refunds: the amount in the asset's own units, as a decimal string.
    #[serde(default)]
    pub asset_amount: Option<String>,
    /// Crypto refunds: presentment units per asset unit, as a decimal string.
    #[serde(default)]
    pub rate: Option<String>,
    /// Crypto refunds: the provider quote the refund was priced with.
    #[serde(default)]
    pub provider_quote_id: Option<String>,
    /// Whether this refund returns the surplus of an overpaid crypto payment.
    #[serde(default)]
    pub overpay_return: bool,
    /// When the refund was created, ISO 8601.
    pub created_at: String,
    /// When the refund last changed, ISO 8601.
    pub updated_at: String,
}

/// Where a crypto refund was sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RefundDestination {
    /// Receiving address.
    pub address: String,
    /// Network of the address, for example `solana`.
    pub network: String,
    /// Asset code, for example `usdc`.
    #[serde(default)]
    pub asset: Option<String>,
    /// Memo or tag some networks need.
    #[serde(default)]
    pub memo: Option<String>,
}

params! {
    /// Filters of `refunds().list(..)`.
    pub struct ListRefunds {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only refunds of this payment.
        payment_id: String,
        /// Only refunds of this charge.
        charge_id: String,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}
