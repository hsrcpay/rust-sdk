//! Charges: one provider attempt of a payment. A confirm creates them; they are read-only.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::routing_plans::RoutingOrigin;
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Charges: `retrieve` and `list`.
    pub fn charges(&self) -> Charges<'_> {
        Charges { http: self.http() }
    }
}

/// The charges API. Get it with [`Client::charges`].
#[derive(Debug, Clone, Copy)]
pub struct Charges<'a> {
    http: &'a HttpClient,
}

impl Charges<'_> {
    /// Returns one charge. `GET /v1/charges/{id}`
    pub fn retrieve(&self, charge_id: &str) -> Call<Charge> {
        self.retrieve_with(charge_id, RetrieveCharge::new())
    }

    /// Returns one charge, with the expansions in `params`. `GET /v1/charges/{id}`
    pub fn retrieve_with(&self, charge_id: &str, params: RetrieveCharge) -> Call<Charge> {
        Call::data(self.http, Request::get(&["v1", "charges", charge_id]).query(&params))
    }

    /// Returns one page of the charges of an account. `GET /v1/charges`
    pub fn list(&self, params: ListCharges) -> Call<Page<Charge>> {
        Call::page(self.http, Request::get(&["v1", "charges"]).query(&params))
    }
}

string_enum! {
    /// Status of a charge.
    pub enum ChargeStatus {
        /// Created, not sent to the provider yet.
        Created = "CREATED",
        /// The customer must complete a step (3D Secure, a redirect, a QR code or a transfer).
        RequiresAction = "REQUIRES_ACTION",
        /// Authorized by the issuer.
        Authorized = "AUTHORIZED",
        /// Authorized and waiting for capture.
        RequiresCapture = "REQUIRES_CAPTURE",
        /// Part of the authorized amount was captured.
        PartiallyCaptured = "PARTIALLY_CAPTURED",
        /// Captured.
        Captured = "CAPTURED",
        /// Canceled (voided).
        Canceled = "CANCELED",
        /// Failed.
        Failed = "FAILED",
        /// Refunded.
        Refunded = "REFUNDED",
        /// Expired.
        Expired = "EXPIRED",
        /// Declined by the issuer or the provider.
        Declined = "DECLINED",
        /// Async methods: the provider saw the payment and it is not final yet.
        Processing = "PROCESSING",
        /// Crypto: less than the quote arrived, outside the tolerance.
        Underpaid = "UNDERPAID",
        /// Crypto: more than the quote arrived, outside the tolerance.
        Overpaid = "OVERPAID",
    }
}

string_enum! {
    /// Why a charge attempt was made.
    pub enum ChargeAttemptReason {
        /// The first attempt of a confirm.
        Initial = "INITIAL",
        /// The routing plan moved on to its next candidate.
        RoutingNextCandidate = "ROUTING_NEXT_CANDIDATE",
        /// The automatic non-3D Secure retry after a verified 3D Secure soft decline.
        ThreeDsVerifiedNonSecureFallback = "THREE_DS_VERIFIED_NON_SECURE_FALLBACK",
        /// The client confirmed again.
        ClientRetry = "CLIENT_RETRY",
    }
}

string_enum! {
    /// Class of a decline.
    pub enum DeclineClass {
        /// Do not retry the same card.
        Hard = "hard",
        /// Another confirm can succeed.
        Soft = "soft",
        /// The provider failed; another confirm can succeed.
        ProviderError = "provider_error",
        /// The outcome is unknown.
        Indeterminate = "indeterminate",
        /// The issuer asks for authentication (3D Secure).
        AuthenticationRequired = "authentication_required",
    }
}

string_enum! {
    /// What the customer did, or has to do, on an attempt.
    pub enum CustomerAction {
        /// Nothing.
        None = "none",
        /// 3D Secure.
        ThreeDs = "three_ds",
        /// A redirect to a provider or wallet page.
        Redirect = "redirect",
        /// Scan a QR code.
        Qr = "qr",
        /// Send a crypto transfer.
        PushTransfer = "push_transfer",
    }
}

string_enum! {
    /// Provider operation of an attempt.
    pub enum ChargeOperation {
        /// Authorize and capture in one call.
        Sale = "sale",
        /// Authorize only.
        Authorize = "authorize",
    }
}

string_enum! {
    /// How a charge is captured.
    pub enum CaptureMode {
        /// The provider captures an authorization.
        Native = "native",
        /// The platform emulates a separate capture.
        Emulated = "emulated",
        /// No capture step.
        None = "none",
    }
}

string_enum! {
    /// Status of a provider authorization record.
    pub enum AuthorizationStatus {
        /// Authorized.
        Authorized = "AUTHORIZED",
        /// Declined.
        Declined = "DECLINED",
    }
}

string_enum! {
    /// Status of a provider capture record.
    pub enum CaptureStatus {
        /// Completed.
        Completed = "COMPLETED",
        /// Failed.
        Failed = "FAILED",
    }
}

string_enum! {
    /// Status of a 3D Secure challenge.
    pub enum ThreeDsChallengeStatus {
        /// Started.
        Initiated = "INITIATED",
        /// The cardholder was authenticated.
        Authenticated = "AUTHENTICATED",
        /// Authentication failed.
        Failed = "FAILED",
    }
}

/// One provider attempt of a payment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Charge {
    /// Charge id.
    pub id: String,
    /// The payment this charge belongs to.
    #[serde(default)]
    pub payment_id: Option<String>,
    /// The payment method that was charged.
    #[serde(default)]
    pub payment_method_id: Option<String>,
    /// Customer of the payment.
    #[serde(default)]
    pub customer_id: Option<String>,
    /// Owning account.
    #[serde(default)]
    pub account_id: Option<String>,
    /// Catalog product sold by the parent payment.
    #[serde(default)]
    pub product_id: Option<String>,
    /// Catalog price sold by the parent payment.
    #[serde(default)]
    pub price_id: Option<String>,
    /// Status of the charge.
    pub status: ChargeStatus,
    /// Amount in minor units.
    pub amount: i64,
    /// Authorized amount in minor units.
    pub authorized_amount: i64,
    /// Captured amount in minor units.
    pub captured_amount: i64,
    /// Refunded amount in minor units.
    pub refunded_amount: i64,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Number of installments.
    pub installments: u32,
    /// Security details reported by the provider.
    #[serde(default)]
    pub security: Option<Value>,
    /// Transaction details reported by the provider.
    #[serde(default)]
    pub transaction: Option<Value>,
    /// Provider exchanges of the charge.
    #[serde(default)]
    pub exchanges: Vec<Value>,
    /// Further provider details.
    #[serde(default)]
    pub details: Value,
    /// Timing of the provider call.
    #[serde(default)]
    pub performance: Option<ChargePerformance>,
    /// Metadata of the charge.
    #[serde(default)]
    pub metadata: Metadata,
    /// The routing plan the charge ran in.
    #[serde(default)]
    pub routing_plan_id: Option<String>,
    /// What decided the provider order.
    #[serde(default)]
    pub routing_origin: Option<RoutingOrigin>,
    /// Monotonic attempt number within the payment.
    #[serde(default)]
    pub attempt_no: Option<u32>,
    /// The charge this attempt followed.
    #[serde(default)]
    pub previous_charge_id: Option<String>,
    /// Why this attempt was made.
    #[serde(default)]
    pub attempt_reason: Option<ChargeAttemptReason>,
    /// Class of the decline; `None` when the attempt did not fail.
    #[serde(default)]
    pub decline_class: Option<DeclineClass>,
    /// Provider that ran the attempt, for example `stripe`.
    pub provider_identifier: String,
    /// Provider config that ran the attempt.
    pub payment_provider_config_id: String,
    /// Method key with the processing network, for example `card:visa`.
    pub method_key: String,
    /// Provider operation of the attempt.
    pub operation: ChargeOperation,
    /// How the charge is captured.
    pub capture_mode: CaptureMode,
    /// What the customer did on this attempt.
    pub customer_action: CustomerAction,
    /// Hash of the provider definition the attempt was planned with.
    pub definition_hash: String,
    /// Snapshot of the execution step the attempt ran (never credentials).
    #[serde(default)]
    pub execution: Value,
    /// Crypto charges: the provider quote and the amount received on chain.
    #[serde(default)]
    pub quote: Option<CryptoQuote>,
    /// When the charge was created, ISO 8601.
    pub created_at: String,
    /// When the charge last changed, ISO 8601.
    pub updated_at: String,
    /// When the attempt reached an outcome, ISO 8601.
    #[serde(default)]
    pub completed_at: Option<String>,
    /// When a newer attempt replaced this one, ISO 8601.
    #[serde(default)]
    pub superseded_at: Option<String>,
    /// Outcome summary of this attempt.
    #[serde(default)]
    pub attempt: Option<ChargeAttempt>,
    /// Provider records of the attempt; present with `include_attempt_details`.
    #[serde(default)]
    pub attempt_details: Option<ChargeAttemptDetails>,
}

/// Timing of the provider call of a charge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChargePerformance {
    /// Duration of the provider call.
    #[serde(default)]
    pub duration: Option<f64>,
}

/// Crypto quote of a charge and the amount received on chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CryptoQuote {
    /// Asset code, for example `usdc`.
    pub asset: String,
    /// Network, for example `solana`.
    pub network: String,
    /// Quoted asset amount, as a decimal string.
    pub asset_amount: String,
    /// Presentment currency units per asset unit, as a decimal string.
    pub rate: String,
    /// When the quote expires, ISO 8601.
    pub expires_at: String,
    /// The provider's quote id.
    #[serde(default)]
    pub provider_quote_id: Option<String>,
    /// Asset amount seen on chain, as a decimal string; `None` until funds are seen.
    #[serde(default)]
    pub received_amount: Option<String>,
}

/// Outcome summary of one provider attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChargeAttempt {
    /// The charge of the attempt.
    pub charge_id: String,
    /// Monotonic attempt number within the payment.
    #[serde(default)]
    pub attempt_no: Option<u32>,
    /// Why the attempt was made.
    pub attempt_reason: ChargeAttemptReason,
    /// What the customer did on this attempt.
    pub customer_action: CustomerAction,
    /// 3D Secure status reported by the provider.
    #[serde(default)]
    pub three_ds_status: Option<String>,
    /// Class of the decline; `None` when the attempt did not fail.
    #[serde(default)]
    pub decline_class: Option<DeclineClass>,
    /// Platform decline code.
    #[serde(default)]
    pub decline_code: Option<String>,
    /// Raw provider decline code.
    #[serde(default)]
    pub provider_decline_code: Option<String>,
    /// Whether another confirm can make sense (soft declines and provider errors).
    pub retryable: bool,
}

/// Provider records of one attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChargeAttemptDetails {
    /// Authorizations.
    #[serde(default)]
    pub authorizations: Vec<ChargeAuthorization>,
    /// Captures.
    #[serde(default)]
    pub captures: Vec<ChargeCapture>,
    /// 3D Secure challenges.
    #[serde(default)]
    pub three_ds_challenges: Vec<ThreeDsChallenge>,
}

/// Response fields of the card network, as reported by the provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NetworkResponse {
    /// The provider's reference.
    #[serde(default)]
    pub provider_reference: Option<String>,
    /// Authorization code.
    #[serde(default)]
    pub auth_code: Option<String>,
    /// Retrieval reference number.
    #[serde(default)]
    pub rrn: Option<String>,
    /// System trace audit number.
    #[serde(default)]
    pub stan: Option<String>,
    /// Host response code.
    #[serde(default)]
    pub host_response_code: Option<String>,
    /// Response code.
    #[serde(default)]
    pub response_code: Option<String>,
    /// Response message.
    #[serde(default)]
    pub response_message: Option<String>,
}

/// 3D Secure fields, as reported by the provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ThreeDsData {
    /// Electronic commerce indicator.
    #[serde(default)]
    pub eci: Option<String>,
    /// Cardholder authentication verification value.
    #[serde(default)]
    pub cavv: Option<String>,
    /// 3D Secure 1 transaction id.
    #[serde(default)]
    pub xid: Option<String>,
    /// MD status.
    #[serde(default)]
    pub md_status: Option<String>,
    /// Transaction id (the `xid`).
    #[serde(default)]
    pub transaction_id: Option<String>,
    /// Directory server transaction id.
    #[serde(default)]
    pub ds_trans_id: Option<String>,
    /// ACS transaction id.
    #[serde(default)]
    pub acs_trans_id: Option<String>,
    /// 3D Secure version.
    #[serde(default)]
    pub three_ds_version: Option<String>,
    /// Transaction status.
    #[serde(default)]
    pub trans_status: Option<String>,
    /// Authentication value.
    #[serde(default)]
    pub authentication_value: Option<String>,
    /// Whether the liability shifted to the issuer.
    #[serde(default)]
    pub liability_shift: Option<bool>,
    /// Enrollment status.
    #[serde(default)]
    pub enrolled: Option<String>,
}

/// A provider authorization of an attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChargeAuthorization {
    /// Record id.
    pub id: String,
    /// Payment id.
    pub payment_id: String,
    /// Charge id.
    pub charge_id: String,
    /// Status of the authorization.
    pub status: AuthorizationStatus,
    /// Authorized amount in minor units.
    #[serde(default)]
    pub amount: Option<i64>,
    /// Currency of the amount.
    #[serde(default)]
    pub currency: Option<Currency>,
    /// Error reported by the provider.
    #[serde(default)]
    pub error: Option<String>,
    /// Network response fields.
    #[serde(flatten)]
    pub network: NetworkResponse,
    /// 3D Secure fields.
    #[serde(flatten)]
    pub three_ds: ThreeDsData,
    /// When the record was created, ISO 8601.
    pub created_at: String,
    /// When the record last changed, ISO 8601.
    pub updated_at: String,
}

/// A provider capture of an attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChargeCapture {
    /// Record id.
    pub id: String,
    /// Payment id.
    pub payment_id: String,
    /// Charge id.
    pub charge_id: String,
    /// Captured amount in minor units.
    pub amount: i64,
    /// Currency of the amount.
    pub currency: Currency,
    /// Status of the capture.
    pub status: CaptureStatus,
    /// The authorization that was captured.
    #[serde(default)]
    pub authorization_id: Option<String>,
    /// Network response fields.
    #[serde(flatten)]
    pub network: NetworkResponse,
    /// 3D Secure fields.
    #[serde(flatten)]
    pub three_ds: ThreeDsData,
    /// When the record was created, ISO 8601.
    pub created_at: String,
    /// When the record last changed, ISO 8601.
    pub updated_at: String,
}

/// A 3D Secure challenge of an attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ThreeDsChallenge {
    /// Record id.
    pub id: String,
    /// Payment id.
    pub payment_id: String,
    /// Charge id.
    pub charge_id: String,
    /// Status of the challenge.
    pub status: ThreeDsChallengeStatus,
    /// Error code.
    #[serde(default)]
    pub error_code: Option<String>,
    /// Error message.
    #[serde(default)]
    pub error_message: Option<String>,
    /// Note added by HSRCPay.
    #[serde(default)]
    pub hsrcpay_comment: Option<String>,
    /// The provider's reference.
    #[serde(default)]
    pub provider_reference: Option<String>,
    /// 3D Secure fields.
    #[serde(flatten)]
    pub three_ds: ThreeDsData,
    /// When the record was created, ISO 8601.
    pub created_at: String,
    /// When the record last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// Options of `charges().retrieve_with(..)`.
    pub struct RetrieveCharge {
        /// Embed `attempt_details`: the authorizations, captures and 3D Secure challenges of the attempt.
        include_attempt_details: bool,
    }
}

params! {
    /// Filters of `charges().list(..)`.
    pub struct ListCharges {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}
