//! Disputes: chargebacks opened by cardholders. Answer them with evidence or accept them, and rehearse the flow in
//! the sandbox.
//!
//! Every call takes an optional `account_id`; with an API key it can be left out. Refusals carry their code in
//! the error: `dispute_evidence_window_closed` (409), `dispute_not_awaiting_response` (409),
//! `dispute_evidence_missing` (400), `dispute_already_open` (409) and `dispute_test_mode_only` (403).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Disputes: `list`, `retrieve`, `update`, `accept`, `create_test` and `close_test`.
    pub fn disputes(&self) -> Disputes<'_> {
        Disputes { http: self.http() }
    }
}

/// The disputes API. Get it with [`Client::disputes`].
#[derive(Debug, Clone, Copy)]
pub struct Disputes<'a> {
    http: &'a HttpClient,
}

impl Disputes<'_> {
    /// Returns one page of disputes, newest first. `GET /v1/disputes`
    pub fn list(&self, params: ListDisputes) -> Call<Page<Dispute>> {
        Call::page(self.http, Request::get(&["v1", "disputes"]).query(&params))
    }

    /// Returns one dispute with its evidence. `GET /v1/disputes/{id}`
    pub fn retrieve(&self, dispute_id: &str) -> Call<Dispute> {
        self.retrieve_with(dispute_id, RetrieveDispute::new())
    }

    /// Returns one dispute with its evidence, with options. `GET /v1/disputes/{id}`
    pub fn retrieve_with(&self, dispute_id: &str, params: RetrieveDispute) -> Call<Dispute> {
        Call::data(self.http, Request::get(&["v1", "disputes", dispute_id]).query(&params))
    }

    /// Saves evidence and metadata while the dispute needs a response. `PATCH /v1/disputes/{id}`
    ///
    /// Evidence fields merge, and an empty string clears one. `submit: true` sends the evidence to the issuer:
    /// the dispute moves to `under_review` and the evidence locks. Refused with 409
    /// `dispute_evidence_window_closed` after the due date, 409 `dispute_not_awaiting_response` once submitted,
    /// and 400 `dispute_evidence_missing` when submitting without evidence.
    pub fn update(&self, dispute_id: &str, params: UpdateDispute) -> Call<Dispute> {
        let request = Request::patch(&["v1", "disputes", dispute_id])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Concedes the dispute without evidence: it closes as `lost` and cannot be reopened.
    /// `POST /v1/disputes/{id}/accept`
    pub fn accept(&self, dispute_id: &str) -> Call<Dispute> {
        self.accept_with(dispute_id, AcceptDispute::new())
    }

    /// Concedes the dispute without evidence, with options. `POST /v1/disputes/{id}/accept`
    pub fn accept_with(&self, dispute_id: &str, params: AcceptDispute) -> Call<Dispute> {
        let request = Request::post(&["v1", "disputes", dispute_id, "accept"]).query(&params).json(&json!({}));
        Call::data(self.http, request)
    }

    /// Opens a dispute on a captured payment so dispute handling can be rehearsed. `POST /v1/disputes`
    ///
    /// Test keys only: a live key is refused with 403 `dispute_test_mode_only`. A charge has at most one open
    /// dispute (409 `dispute_already_open`).
    pub fn create_test(&self, params: CreateTestDispute) -> Call<Dispute> {
        let request =
            Request::post(&["v1", "disputes"]).query_param("account_id", params.account_id.as_deref()).json(&params);
        Call::data(self.http, request)
    }

    /// Plays the issuer's decision on an open test dispute. `POST /v1/disputes/{id}/close`
    ///
    /// Test keys only: a live key is refused with 403 `dispute_test_mode_only`.
    pub fn close_test(&self, dispute_id: &str, params: CloseTestDispute) -> Call<Dispute> {
        let request = Request::post(&["v1", "disputes", dispute_id, "close"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Where a dispute stands.
    pub enum DisputeStatus {
        /// Waiting for your evidence.
        NeedsResponse = "needs_response",
        /// Evidence was sent; the issuer decides.
        UnderReview = "under_review",
        /// Decided in your favor.
        Won = "won",
        /// Decided against you, or accepted.
        Lost = "lost",
    }
}

string_enum! {
    /// Why the cardholder disputes the charge.
    pub enum DisputeReason {
        /// The cardholder did not authorize the charge.
        Fraudulent = "fraudulent",
        /// The cardholder was charged twice.
        Duplicate = "duplicate",
        /// The goods or service never arrived.
        ProductNotReceived = "product_not_received",
        /// The goods or service were not as described.
        ProductUnacceptable = "product_unacceptable",
        /// A canceled subscription was still charged.
        SubscriptionCanceled = "subscription_canceled",
        /// A promised refund was not made.
        CreditNotProcessed = "credit_not_processed",
        /// The cardholder does not recognize the charge.
        Unrecognized = "unrecognized",
        /// Any other reason.
        General = "general",
    }
}

string_enum! {
    /// The decision played on a test dispute.
    pub enum DisputeOutcome {
        /// Decided in your favor.
        Won = "won",
        /// Decided against you.
        Lost = "lost",
    }
}

/// A chargeback opened by a cardholder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Dispute {
    /// Dispute id.
    pub id: String,
    /// Account the dispute belongs to.
    pub account_id: String,
    /// Disputed payment.
    pub payment_id: String,
    /// Disputed charge.
    pub charge_id: String,
    /// Disputed amount in minor units.
    pub amount: i64,
    /// Currency of the amount.
    pub currency: Currency,
    /// Why the cardholder disputes the charge.
    pub reason: DisputeReason,
    /// Where the dispute stands.
    pub status: DisputeStatus,
    /// The evidence saved so far.
    #[serde(default)]
    pub evidence: DisputeEvidence,
    /// You must respond before this time, ISO 8601.
    pub evidence_due_by: String,
    /// Reference of the dispute at the provider.
    #[serde(default)]
    pub provider_reference: Option<String>,
    /// Your key-value data. Values are strings.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the evidence was sent, ISO 8601.
    #[serde(default)]
    pub submitted_at: Option<String>,
    /// When the dispute was decided, ISO 8601.
    #[serde(default)]
    pub closed_at: Option<String>,
    /// When the dispute was opened, ISO 8601.
    pub created_at: String,
    /// When the dispute last changed, ISO 8601.
    pub updated_at: String,
}

/// Your answer to a dispute. Every field is optional until submission.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DisputeEvidence {
    /// What was sold.
    #[serde(default)]
    pub product_description: Option<String>,
    /// Name of the customer.
    #[serde(default)]
    pub customer_name: Option<String>,
    /// Email address of the customer.
    #[serde(default)]
    pub customer_email: Option<String>,
    /// Communication with the customer.
    #[serde(default)]
    pub customer_communication: Option<String>,
    /// Shipping carrier.
    #[serde(default)]
    pub shipping_carrier: Option<String>,
    /// Shipping tracking number.
    #[serde(default)]
    pub shipping_tracking_number: Option<String>,
    /// Shipping date.
    #[serde(default)]
    pub shipping_date: Option<String>,
    /// Your refund policy.
    #[serde(default)]
    pub refund_policy: Option<String>,
    /// Your cancellation policy.
    #[serde(default)]
    pub cancellation_policy: Option<String>,
    /// Any other evidence.
    #[serde(default)]
    pub uncategorized_text: Option<String>,
}

/// Metadata of a dispute: string values only.
pub type DisputeMetadata = BTreeMap<String, String>;

params! {
    /// Filters of `disputes().list(..)`.
    pub struct ListDisputes {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only disputes in this status.
        status: DisputeStatus,
        /// Only disputes of this payment.
        payment_id: String,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Options of `disputes().retrieve_with(..)`.
    pub struct RetrieveDispute {
        /// Account of the dispute. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Options of `disputes().accept_with(..)`.
    pub struct AcceptDispute {
        /// Account of the dispute. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `disputes().update(..)`.
    pub struct UpdateDispute {
        query {
            /// Account of the dispute. Defaults to the account of the API key.
            account_id: String,
        }
        /// Evidence to save. Fields merge with the saved ones; an empty string clears one.
        evidence: DisputeEvidenceInput,
        /// Your key-value data.
        metadata: DisputeMetadata,
        /// Sends the evidence to the issuer. The dispute moves to `under_review` and the evidence locks.
        submit: bool,
    }
}

params! {
    /// Evidence given with `disputes().update(..)`. Free text holds up to 5000 characters, references up to 500.
    pub struct DisputeEvidenceInput {
        /// What was sold.
        product_description: String,
        /// Name of the customer.
        customer_name: String,
        /// Email address of the customer.
        customer_email: String,
        /// Communication with the customer.
        customer_communication: String,
        /// Shipping carrier.
        shipping_carrier: String,
        /// Shipping tracking number.
        shipping_tracking_number: String,
        /// Shipping date.
        shipping_date: String,
        /// Your refund policy.
        refund_policy: String,
        /// Your cancellation policy.
        cancellation_policy: String,
        /// Any other evidence.
        uncategorized_text: String,
    }
}

params! {
    /// Parameters of `disputes().create_test(..)`.
    pub struct CreateTestDispute {
        required {
            /// Captured payment to dispute.
            payment_id: String,
        }
        query {
            /// Account of the payment. Defaults to the account of the API key.
            account_id: String,
        }
        /// Why the charge is disputed.
        reason: DisputeReason,
        /// Disputed amount in minor units. Defaults to the captured amount still held on the payment.
        amount: i64,
        /// Your key-value data.
        metadata: DisputeMetadata,
    }
}

params! {
    /// Parameters of `disputes().close_test(..)`.
    pub struct CloseTestDispute {
        required {
            /// The issuer's decision.
            outcome: DisputeOutcome,
        }
        query {
            /// Account of the dispute. Defaults to the account of the API key.
            account_id: String,
        }
    }
}
