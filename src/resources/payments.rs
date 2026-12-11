//! Payments: create a payment, confirm it with a payment method, then capture, cancel or refund it.
//!
//! Creating a payment does not move money: `confirm` attaches a payment method and runs the attempt. A declined
//! card is not an error: `confirm` returns [`ConfirmResult::ok`] `false` with the decline in
//! [`ConfirmResult::latest_attempt`].

use std::fmt;

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::charges::{Charge, ChargeAttempt, CustomerAction};
use crate::http::{Call, HttpClient, Request};
pub use crate::payment_methods::{MethodKind, WalletBrand};
use crate::refunds::RefundReason;
use crate::routing_plans::{RoutingOrigin, RoutingPlan};
use crate::{Client, Currency, Metadata, Page, PublicClient};

impl Client {
    /// Payments: `create`, `retrieve`, `list`, `confirm`, `capture`, `cancel`, `refund`, `accept`, `methods`
    /// and `timeline`.
    pub fn payments(&self) -> Payments<'_> {
        Payments { http: self.http() }
    }
}

impl PublicClient {
    /// Payments as a publishable key may use them: `retrieve`, `confirm`, `methods` and `timeline`.
    pub fn payments(&self) -> PublicPayments<'_> {
        PublicPayments { http: self.http() }
    }
}

/// The payments API. Get it with [`Client::payments`].
#[derive(Debug, Clone, Copy)]
pub struct Payments<'a> {
    http: &'a HttpClient,
}

/// The payment calls open to a publishable key. Get it with [`PublicClient::payments`].
///
/// The payment id comes from preparing a checkout session. Creating, capturing, cancelling and refunding need a
/// secret key and [`Client::payments`].
#[derive(Debug, Clone, Copy)]
pub struct PublicPayments<'a> {
    http: &'a HttpClient,
}

impl Payments<'_> {
    /// Creates a payment in `CREATED`. `POST /v1/payments`
    ///
    /// Without `amount` and `price_id` the API charges 100 minor units.
    pub fn create(&self, params: CreatePayment) -> Call<Payment> {
        Call::data(
            self.http,
            Request::post(&["v1", "payments"]).query_param("account_id", params.account_id.as_deref()).json(&params),
        )
    }

    /// Returns one payment. `GET /v1/payments/{id}`
    pub fn retrieve(&self, payment_id: &str) -> Call<Payment> {
        retrieve(self.http, payment_id, RetrievePayment::new())
    }

    /// Returns one payment, with the expansions in `params`. `GET /v1/payments/{id}`
    pub fn retrieve_with(&self, payment_id: &str, params: RetrievePayment) -> Call<Payment> {
        retrieve(self.http, payment_id, params)
    }

    /// Returns one page of the payments of an account. `GET /v1/payments`
    pub fn list(&self, params: ListPayments) -> Call<Page<Payment>> {
        Call::page(self.http, Request::get(&["v1", "payments"]).query(&params))
    }

    /// Attaches a payment method and runs the attempt. `POST /v1/payments/{id}/confirm`
    ///
    /// Pass an idempotency key with [`Call::idempotency_key`]: the same key on the same payment returns the first
    /// result instead of confirming again, and only then does the SDK retry the call. While the outcome of an
    /// earlier attempt is unknown the API answers `409` with `payment_outcome_pending`.
    pub fn confirm(&self, payment_id: &str, params: ConfirmPayment) -> Call<ConfirmedPayment> {
        confirm(self.http, payment_id, params)
    }

    /// Captures an authorized payment in full. `POST /v1/payments/{id}/capture`
    pub fn capture(&self, payment_id: &str) -> Call<Payment> {
        Call::data(self.http, Request::post(&["v1", "payments", payment_id, "capture"]))
    }

    /// Voids an authorized payment before capture. `POST /v1/payments/{id}/cancel`
    pub fn cancel(&self, payment_id: &str) -> Call<Payment> {
        Call::data(self.http, Request::post(&["v1", "payments", payment_id, "cancel"]))
    }

    /// Refunds a succeeded payment in full. `POST /v1/payments/{id}/refund`
    ///
    /// On a crypto payment in `REQUIRES_REVIEW` it returns everything received and cancels the payment.
    pub fn refund(&self, payment_id: &str, params: RefundPayment) -> Call<Payment> {
        Call::data(self.http, Request::post(&["v1", "payments", payment_id, "refund"]).json(&params))
    }

    /// Accepts the received funds of a crypto payment in `REQUIRES_REVIEW`; the payment succeeds.
    /// `POST /v1/payments/{id}/accept`
    ///
    /// Underpaid: the received amount is captured at the quote rate. Overpaid: the full amount is captured;
    /// return the difference with a refund that sets `overpay_return`.
    pub fn accept(&self, payment_id: &str) -> Call<Payment> {
        Call::data(self.http, Request::post(&["v1", "payments", payment_id, "accept"]))
    }

    /// Lists the payment methods this payment can be paid with. `GET /v1/payments/{id}/methods`
    pub fn methods(&self, payment_id: &str) -> Call<AvailableMethods> {
        methods(self.http, payment_id)
    }

    /// Returns one page of the timeline of a payment, oldest first. `GET /v1/payments/{id}/timeline`
    ///
    /// The timeline is cursor based: pass the last entry id as `starting_after` while `has_more` is true. The
    /// merchant can switch it off for API keys; the API then answers `403`.
    pub fn timeline(&self, payment_id: &str, params: ListTimeline) -> Call<Timeline> {
        timeline(self.http, payment_id, params)
    }
}

impl PublicPayments<'_> {
    /// Returns one payment. `GET /v1/payments/{id}`
    pub fn retrieve(&self, payment_id: &str) -> Call<Payment> {
        retrieve(self.http, payment_id, RetrievePayment::new())
    }

    /// Returns one payment, with the expansions in `params`. `GET /v1/payments/{id}`
    pub fn retrieve_with(&self, payment_id: &str, params: RetrievePayment) -> Call<Payment> {
        retrieve(self.http, payment_id, params)
    }

    /// Attaches the payer's payment method and runs the attempt. `POST /v1/payments/{id}/confirm`
    ///
    /// Pass an idempotency key with [`Call::idempotency_key`] so the SDK can retry the call safely.
    pub fn confirm(&self, payment_id: &str, params: ConfirmPayment) -> Call<ConfirmedPayment> {
        confirm(self.http, payment_id, params)
    }

    /// Lists the payment methods this payment can be paid with. `GET /v1/payments/{id}/methods`
    pub fn methods(&self, payment_id: &str) -> Call<AvailableMethods> {
        methods(self.http, payment_id)
    }

    /// Returns one page of the timeline of a payment, oldest first. `GET /v1/payments/{id}/timeline`
    pub fn timeline(&self, payment_id: &str, params: ListTimeline) -> Call<Timeline> {
        timeline(self.http, payment_id, params)
    }
}

fn retrieve(http: &HttpClient, payment_id: &str, params: RetrievePayment) -> Call<Payment> {
    Call::data(http, Request::get(&["v1", "payments", payment_id]).query(&params))
}

fn confirm(http: &HttpClient, payment_id: &str, params: ConfirmPayment) -> Call<ConfirmedPayment> {
    Call::data(http, Request::post(&["v1", "payments", payment_id, "confirm"]).json(&params).honors_idempotency_key())
}

fn methods(http: &HttpClient, payment_id: &str) -> Call<AvailableMethods> {
    Call::data(http, Request::get(&["v1", "payments", payment_id, "methods"]))
}

fn timeline(http: &HttpClient, payment_id: &str, params: ListTimeline) -> Call<Timeline> {
    Call::data(http, Request::get(&["v1", "payments", payment_id, "timeline"]).query(&params))
}

// ---------------------------------------------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------------------------------------------

string_enum! {
    /// Status of a payment.
    pub enum PaymentStatus {
        /// Created, waiting for confirm.
        Created = "CREATED",
        /// No method yet, or the last attempt failed.
        RequiresPaymentMethod = "REQUIRES_PAYMENT_METHOD",
        /// The payer must complete a step: 3D Secure, a redirect, a QR code or a transfer.
        RequiresAction = "REQUIRES_ACTION",
        /// An attempt is running, or the provider has not finished.
        Processing = "PROCESSING",
        /// Crypto funds arrived outside the quote tolerance: accept or refund them.
        RequiresReview = "REQUIRES_REVIEW",
        /// Collected.
        Succeeded = "SUCCEEDED",
        /// Authorized, waiting for capture.
        Authorized = "AUTHORIZED",
        /// Canceled.
        Canceled = "CANCELED",
        /// Refunded.
        Refunded = "REFUNDED",
        /// Expired.
        Expired = "EXPIRED",
    }
}

string_enum! {
    /// When a payment is captured.
    pub enum CaptureMethod {
        /// Captured on success (the default).
        Automatic = "automatic",
        /// Only authorized; capture it later with `payments().capture(..)`.
        Manual = "manual",
    }
}

string_enum! {
    /// 3D Secure use of card attempts.
    pub enum CardAuthentication {
        /// 3D Secure first, then non-3D Secure under the fallback rules (the default).
        Automatic = "automatic",
        /// Only 3D Secure.
        Required = "required",
        /// Only non-3D Secure.
        Off = "off",
    }
}

string_enum! {
    /// Who initiates a payment with a saved method.
    pub enum Reuse {
        /// The customer is present.
        CustomerInitiated = "customer_initiated",
        /// The merchant charges without the customer.
        MerchantInitiated = "merchant_initiated",
    }
}

string_enum! {
    /// Where the customer pays; picks a redirect or a QR code for wallets.
    pub enum Channel {
        /// A web page.
        Web = "web",
        /// A mobile app.
        MobileApp = "mobile_app",
    }
}

string_enum! {
    /// Severity of a timeline entry.
    pub enum TimelineSeverity {
        /// Neutral.
        Neutral = "neutral",
        /// Information.
        Info = "info",
        /// Success.
        Success = "success",
        /// Warning.
        Warning = "warning",
        /// Failure.
        Danger = "danger",
    }
}

string_enum! {
    /// Who caused a timeline entry.
    pub enum TimelineActor {
        /// The platform.
        System = "system",
        /// The payment provider.
        Provider = "provider",
        /// The merchant.
        Merchant = "merchant",
        /// The customer.
        Customer = "customer",
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Responses
// ---------------------------------------------------------------------------------------------------------------

/// A payment. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Payment {
    /// Payment id.
    pub id: String,
    /// Owning account.
    #[serde(default)]
    pub account_id: Option<String>,
    /// Customer of the payment.
    #[serde(default)]
    pub customer_id: Option<String>,
    /// Catalog product this payment sells.
    #[serde(default)]
    pub product_id: Option<String>,
    /// Catalog price this payment sells.
    #[serde(default)]
    pub price_id: Option<String>,
    /// Amount in minor units.
    pub amount: i64,
    /// Currency of the amount.
    pub currency: Currency,
    /// Status of the payment.
    pub status: PaymentStatus,
    /// Metadata of the payment.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the payment was created, ISO 8601.
    pub created_at: String,
    /// When the payment last changed, ISO 8601.
    pub updated_at: String,
    /// Checkout session that created the payment.
    #[serde(default)]
    pub checkout_session_id: Option<String>,
    /// Number of installments.
    #[serde(default)]
    pub installments: Option<u32>,
    /// What the payment asks for: capture, card authentication, pinned configs.
    #[serde(default)]
    pub preferences: PaymentPreferences,
    /// What the customer does next while the payment is `REQUIRES_ACTION`; `None` otherwise.
    #[serde(default)]
    pub next_action: Option<NextAction>,
    /// What decided the provider order of the last confirm.
    #[serde(default)]
    pub routing_origin: Option<RoutingOrigin>,
    /// Charges of the payment; present with `include_charges`.
    #[serde(default)]
    pub charges: Option<Vec<Charge>>,
    /// Outcome of the active charge; present with `include_charges`.
    #[serde(default)]
    pub latest_attempt: Option<ChargeAttempt>,
    /// The linked customer; present with `include_customer`.
    #[serde(default)]
    pub customer: Option<Value>,
    /// Routing plans of the payment; present with `include_routing_plans`.
    #[serde(default)]
    pub routing_plans: Option<Vec<RoutingPlan>>,
    /// Timeline events of the payment; present with `include_events`.
    #[serde(default)]
    pub events: Option<Vec<Value>>,
}

/// What the customer does next: open a page, scan a QR code or send a crypto transfer.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum NextAction {
    /// Open the one-time `url` of a 3D Secure form.
    #[non_exhaustive]
    ThreeDsForm {
        /// One-time URL of the form.
        url: String,
    },
    /// Open the one-time `url` of a provider or wallet page.
    #[non_exhaustive]
    Redirect {
        /// One-time URL of the page.
        url: String,
    },
    /// Show `data` as a QR code to scan with the wallet app.
    #[non_exhaustive]
    Qr {
        /// QR code content.
        data: String,
        /// When the code expires, ISO 8601.
        expires_at: Option<String>,
    },
    /// Send a crypto transfer to a deposit address.
    #[non_exhaustive]
    PushTransfer {
        /// Deposit address.
        address: String,
        /// Asset code, for example `usdc`.
        asset: String,
        /// Network, for example `solana`.
        network: String,
        /// Asset amount, as a decimal string.
        amount: String,
        /// When the deposit expires, ISO 8601.
        expires_at: String,
        /// Memo or tag some networks need.
        memo: Option<String>,
    },
    /// An action this version of the SDK does not know yet, as sent.
    Unknown(Value),
}

impl NextAction {
    /// The `type` of the action, for example `redirect`.
    pub fn kind(&self) -> &str {
        match self {
            NextAction::ThreeDsForm { .. } => "three_ds_form",
            NextAction::Redirect { .. } => "redirect",
            NextAction::Qr { .. } => "qr",
            NextAction::PushTransfer { .. } => "push_transfer",
            NextAction::Unknown(value) => value.get("type").and_then(Value::as_str).unwrap_or(""),
        }
    }
}

/// The wire shape of the known next actions.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownNextAction {
    ThreeDsForm {
        url: String,
    },
    Redirect {
        url: String,
    },
    Qr {
        data: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<String>,
    },
    PushTransfer {
        address: String,
        asset: String,
        network: String,
        amount: String,
        expires_at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        memo: Option<String>,
    },
}

impl Serialize for NextAction {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let known = match self.clone() {
            NextAction::ThreeDsForm { url } => KnownNextAction::ThreeDsForm { url },
            NextAction::Redirect { url } => KnownNextAction::Redirect { url },
            NextAction::Qr { data, expires_at } => KnownNextAction::Qr { data, expires_at },
            NextAction::PushTransfer { address, asset, network, amount, expires_at, memo } => {
                KnownNextAction::PushTransfer { address, asset, network, amount, expires_at, memo }
            }
            NextAction::Unknown(value) => return value.serialize(serializer),
        };
        known.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for NextAction {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        // A new type, or a known type with a shape this SDK cannot read, is kept as sent.
        let Ok(known) = KnownNextAction::deserialize(&value) else {
            return Ok(NextAction::Unknown(value));
        };
        Ok(match known {
            KnownNextAction::ThreeDsForm { url } => NextAction::ThreeDsForm { url },
            KnownNextAction::Redirect { url } => NextAction::Redirect { url },
            KnownNextAction::Qr { data, expires_at } => NextAction::Qr { data, expires_at },
            KnownNextAction::PushTransfer { address, asset, network, amount, expires_at, memo } => {
                NextAction::PushTransfer { address, asset, network, amount, expires_at, memo }
            }
        })
    }
}

/// The result of `payments().confirm(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConfirmedPayment {
    /// The payment after the confirm, with its charges.
    pub payment: Payment,
    /// What the confirm did.
    #[serde(rename = "confirmResult")]
    pub confirm_result: ConfirmResult,
}

/// What a confirm did. A declined card is a successful call with `ok` `false`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConfirmResult {
    /// `true` when the attempt succeeded, needs a customer step, is still processing or awaits review; `false`
    /// when it was declined or failed.
    pub ok: bool,
    /// Outcome of each provider attempt, as the provider adapter reported it.
    #[serde(default)]
    pub results: Vec<Value>,
    /// Outcome of the last provider attempt, as the provider adapter reported it.
    #[serde(rename = "latestResult", default)]
    pub latest_result: Option<Value>,
    /// What the customer does next, when the payment needs a customer step.
    #[serde(rename = "paymentNextAction", default)]
    pub payment_next_action: Option<NextAction>,
    /// Outcome of the last attempt of this confirm: decline class and codes, and whether another confirm is
    /// worthwhile.
    #[serde(default)]
    pub latest_attempt: Option<ChargeAttempt>,
}

/// The payment methods a payment can be paid with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AvailableMethods {
    /// Each method once, however many provider configs can take it.
    pub methods: Vec<AvailableMethod>,
}

/// One payment method a payment can be paid with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AvailableMethod {
    /// Method key, for example `card:visa` or `wallet:cash_app_pay`.
    pub method_key: String,
    /// Kind of the method.
    pub kind: MethodKind,
    /// Display name, for example `Cash App Pay`.
    pub label: String,
    /// What the customer may have to do.
    #[serde(default)]
    pub customer_actions: Vec<CustomerAction>,
    /// Customer countries (ISO 3166-1 alpha-2) the method is limited to; `None` for any country.
    #[serde(default)]
    pub customer_countries: Option<Vec<String>>,
}

/// One page of the timeline of a payment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Timeline {
    /// Entries, oldest first.
    pub entries: Vec<TimelineEntry>,
    /// Whether more entries follow; pass the last entry id as `starting_after` to read them.
    pub has_more: bool,
}

/// One event in the timeline of a payment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimelineEntry {
    /// Entry id, usable as the `starting_after` cursor.
    pub id: String,
    /// Stable event type, for example `fallback.non_secure_started`.
    pub r#type: String,
    /// Stable reason code.
    #[serde(default)]
    pub reason_code: Option<String>,
    /// Severity of the entry.
    pub severity: TimelineSeverity,
    /// Who caused the entry.
    pub actor: TimelineActor,
    /// Values for the message.
    #[serde(default)]
    pub params: Metadata,
    /// When it happened, ISO 8601.
    pub occurred_at: String,
    /// Records the entry is about.
    pub refs: TimelineRefs,
    /// Ready-to-show English text.
    pub default_text: TimelineText,
}

/// Records a timeline entry is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimelineRefs {
    /// Charge id.
    #[serde(default)]
    pub charge_id: Option<String>,
    /// Attempt number.
    #[serde(default)]
    pub attempt_no: Option<u32>,
    /// Routing plan id.
    #[serde(default)]
    pub routing_plan_id: Option<String>,
    /// Id of the ingested provider event.
    #[serde(default)]
    pub ingest_event_id: Option<String>,
    /// Provider, for example `stripe`.
    #[serde(default)]
    pub provider_identifier: Option<String>,
}

/// English text of a timeline entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimelineText {
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
}

// ---------------------------------------------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------------------------------------------

params! {
    /// What a payment asks for. Every field is optional; `card` needs its `authentication`.
    ///
    /// On `confirm` it overrides the payment's preferences for that confirm, and the fields left out keep the
    /// payment's value. Also read back on [`Payment::preferences`], where the API fills in `capture` and `card`.
    /// `create` takes [`CreatePaymentPreferences`]; a `PaymentPreferences` converts into one.
    #[derive(::serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct PaymentPreferences {
        /// Allowed method kinds; unset means every kind the account can use.
        method_kinds: Vec<MethodKind>,
        /// `automatic` (default) captures on success, `manual` only authorizes. Installments need `automatic`.
        capture: CaptureMethod,
        /// Card options.
        card: CardPreferences,
        /// Who initiates a payment with a saved method.
        reuse: Reuse,
        /// Where the customer pays; picks a redirect or a QR code for wallets.
        channel: Channel,
        /// Pins these provider configs, in order; the routing policy is skipped.
        config_ids: Vec<String>,
    }
}

params! {
    /// Card options of [`PaymentPreferences`]. A confirm that overrides them must say the authentication.
    #[derive(::serde::Deserialize)]
    pub struct CardPreferences {
        required {
            /// 3D Secure use: `automatic` (default), `required` or `off`.
            authentication: CardAuthentication,
        }
    }
}

params! {
    /// What a new payment asks for, on `payments().create(..)`. Every field is optional; the API fills in
    /// `automatic` for `capture` and for the card authentication.
    #[serde(rename_all = "camelCase")]
    pub struct CreatePaymentPreferences {
        /// Allowed method kinds; unset means every kind the account can use.
        method_kinds: Vec<MethodKind>,
        /// `automatic` (default) captures on success, `manual` only authorizes. Installments need `automatic`.
        capture: CaptureMethod,
        /// Card options.
        card: CreateCardPreferences,
        /// Who initiates a payment with a saved method.
        reuse: Reuse,
        /// Where the customer pays; picks a redirect or a QR code for wallets.
        channel: Channel,
        /// Pins these provider configs, in order; the routing policy is skipped.
        config_ids: Vec<String>,
    }
}

params! {
    /// Card options of [`CreatePaymentPreferences`]. Every field is optional.
    pub struct CreateCardPreferences {
        /// 3D Secure use: `automatic` (default), `required` or `off`.
        authentication: CardAuthentication,
    }
}

impl From<PaymentPreferences> for CreatePaymentPreferences {
    fn from(preferences: PaymentPreferences) -> Self {
        CreatePaymentPreferences {
            method_kinds: preferences.method_kinds,
            capture: preferences.capture,
            card: preferences.card.map(CreateCardPreferences::from),
            reuse: preferences.reuse,
            channel: preferences.channel,
            config_ids: preferences.config_ids,
        }
    }
}

impl From<CardPreferences> for CreateCardPreferences {
    fn from(card: CardPreferences) -> Self {
        CreateCardPreferences { authentication: Some(card.authentication) }
    }
}

params! {
    /// Parameters of `payments().create(..)`. Every field is optional.
    pub struct CreatePayment {
        query {
            /// Account that owns the new payment. Defaults to the account of the API key.
            account_id: String,
        }
        /// Amount in minor units, at least 10. Leave it out when `price_id` sets the amount.
        amount: i64,
        /// Currency. Defaults to the account's default currency.
        currency: Currency,
        /// Existing customer to attach.
        customer_id: String,
        /// Catalog product this payment sells.
        product_id: String,
        /// Catalog price this payment sells. Without `amount`, its unit amount is charged.
        price_id: String,
        /// What the payment asks for. A [`PaymentPreferences`] converts into it.
        preferences: CreatePaymentPreferences,
        /// Number of installments, 1 to 64. Needs automatic capture.
        installments: u32,
        /// At most 100 keys.
        metadata: Metadata,
    }
}

params! {
    /// Options of `payments().retrieve_with(..)`.
    pub struct RetrievePayment {
        /// Must match the payment's account. Defaults to the account of the API key.
        account_id: String,
        /// Embed `charges` and `latest_attempt`.
        include_charges: bool,
        /// Embed `routing_plans`.
        include_routing_plans: bool,
        /// Embed timeline `events`.
        include_events: bool,
        /// Embed the linked `customer`.
        include_customer: bool,
    }
}

params! {
    /// Filters of `payments().list(..)`.
    pub struct ListPayments {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Only payments of this customer.
        customer_id: String,
        /// Only payments that sold this catalog product.
        product_id: String,
        /// Embed `charges` and `latest_attempt` on each payment.
        include_charges: bool,
        /// Embed `routing_plans` on each payment.
        include_routing_plans: bool,
        /// Embed timeline `events` on each payment.
        include_events: bool,
        /// Embed the linked `customer` on each payment.
        include_customer: bool,
    }
}

params! {
    /// Parameters of `payments().confirm(..)`.
    pub struct ConfirmPayment {
        required {
            /// The payment method to charge.
            payment_method: PaymentMethodInput,
        }
        /// Override of the payment's preferences for this confirm.
        preferences: PaymentPreferences,
        /// The payer's IP address and user agent, for risk checks and 3D Secure.
        payer_identity: PayerIdentity,
    }
}

params! {
    /// Fraud and 3D Secure context of a confirm.
    pub struct PayerIdentity {
        /// The payer's IP address.
        ip_address: Option<String>,
        /// The payer's user agent.
        user_agent: Option<String>,
        /// Enrichment data of the IP address, at most 100 keys.
        ip_address_details: Option<Metadata>,
    }
}

params! {
    /// Parameters of `payments().refund(..)`. Every field is optional.
    pub struct RefundPayment {
        /// Why the payment is refunded.
        reason: RefundReason,
        /// Free text, with the reason `OTHER`.
        reason_other: String,
        /// Metadata of the refund.
        metadata: Metadata,
        /// Crypto payments: where the funds go. Needed when the provider refunds to an address.
        destination: RefundDestinationInput,
        /// Crypto payments: refund only the overpaid difference. Needs a destination.
        overpay_return: bool,
    }
}

params! {
    /// Where a crypto refund is sent.
    pub struct RefundDestinationInput {
        required {
            /// Receiving address.
            address: String,
            /// Network of the address; must match the payment's network.
            network: String,
        }
        /// Asset code, for example `usdc`.
        asset: String,
        /// Memo or destination tag some networks need.
        memo: String,
    }
}

params! {
    /// Parameters of `payments().timeline(..)`.
    pub struct ListTimeline {
        /// Entries per page, 1 to 100 (default 50).
        limit: u32,
        /// Entry id the page starts after (the cursor).
        starting_after: String,
    }
}

/// The payment method of a confirm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PaymentMethodInput {
    /// A saved payment method, by id: `{ "id": .. }`.
    Saved(String),
    /// Card data. `save` keeps the card for later payments.
    Card {
        /// The card.
        card: Card,
        /// Whether to save the payment method.
        save: bool,
    },
    /// A card the payment provider's own page collects. The request carries no card data and the card cannot
    /// be saved.
    HostedCard,
    /// A wallet such as Cash App Pay or Papara.
    Wallet {
        /// The wallet.
        wallet: WalletInput,
        /// Whether to save the payment method.
        save: bool,
    },
    /// A crypto asset on a network.
    Crypto {
        /// The asset and network.
        crypto: CryptoInput,
        /// Whether to save the payment method.
        save: bool,
    },
}

impl PaymentMethodInput {
    /// A saved payment method.
    pub fn saved(payment_method_id: impl Into<String>) -> Self {
        PaymentMethodInput::Saved(payment_method_id.into())
    }

    /// Card data, not saved.
    pub fn card(card: Card) -> Self {
        PaymentMethodInput::Card { card, save: false }
    }

    /// A wallet, not saved.
    pub fn wallet(wallet: WalletInput) -> Self {
        PaymentMethodInput::Wallet { wallet, save: false }
    }

    /// A crypto asset, not saved.
    pub fn crypto(crypto: CryptoInput) -> Self {
        PaymentMethodInput::Crypto { crypto, save: false }
    }

    /// Asks the API to save an inline card, wallet or crypto method for later payments. No effect on the other
    /// variants.
    pub fn save(mut self, value: bool) -> Self {
        if let PaymentMethodInput::Card { save, .. }
        | PaymentMethodInput::Wallet { save, .. }
        | PaymentMethodInput::Crypto { save, .. } = &mut self
        {
            *save = value;
        }
        self
    }
}

impl From<Card> for PaymentMethodInput {
    fn from(card: Card) -> Self {
        PaymentMethodInput::card(card)
    }
}

impl Serialize for PaymentMethodInput {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        fn inline<S: Serializer, T: Serialize>(
            serializer: S,
            kind: &str,
            data: &T,
            save: bool,
        ) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(None)?;
            map.serialize_entry("type", kind)?;
            map.serialize_entry("data", data)?;
            if save {
                map.serialize_entry("save", &true)?;
            }
            map.end()
        }
        match self {
            PaymentMethodInput::Saved(id) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("id", id)?;
                map.end()
            }
            PaymentMethodInput::Card { card, save } => inline(serializer, "card", card, *save),
            PaymentMethodInput::HostedCard => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("type", "card")?;
                map.serialize_entry("hosted", &true)?;
                map.end()
            }
            PaymentMethodInput::Wallet { wallet, save } => inline(serializer, "wallet", wallet, *save),
            PaymentMethodInput::Crypto { crypto, save } => inline(serializer, "crypto", crypto, *save),
        }
    }
}

/// Card data of a confirm. Its `Debug` output hides the card number and the CVV.
#[derive(Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Card {
    /// Cardholder name.
    pub name: String,
    /// Card number, digits only.
    pub pan: String,
    /// Expiry month, `1` to `12`.
    pub month: String,
    /// Expiry year, two or four digits.
    pub year: String,
    /// Security code. Optional: some flows send none. `None` and an empty string are both sent as no CVV.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cvv: Option<String>,
}

impl Card {
    /// Card data from its parts, with the security code.
    pub fn new(
        name: impl Into<String>,
        pan: impl Into<String>,
        month: impl Into<String>,
        year: impl Into<String>,
        cvv: impl Into<String>,
    ) -> Self {
        Card::without_cvv(name, pan, month, year).cvv(cvv)
    }

    /// Card data without a security code, for the flows that send none.
    pub fn without_cvv(
        name: impl Into<String>,
        pan: impl Into<String>,
        month: impl Into<String>,
        year: impl Into<String>,
    ) -> Self {
        Card { name: name.into(), pan: pan.into(), month: month.into(), year: year.into(), cvv: None }
    }

    /// Sets the security code.
    pub fn cvv(mut self, cvv: impl Into<String>) -> Self {
        self.cvv = Some(cvv.into());
        self
    }
}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits: Vec<char> = self.pan.chars().filter(char::is_ascii_digit).collect();
        // The last four digits only when the number is long enough to stay unidentifiable.
        let pan = if digits.len() >= 12 {
            let last4: String = digits[digits.len() - 4..].iter().collect();
            format!("****{last4}")
        } else {
            "****".to_owned()
        };
        f.debug_struct("Card")
            .field("name", &self.name)
            .field("pan", &pan)
            .field("month", &self.month)
            .field("year", &self.year)
            .field("cvv", &self.cvv.as_ref().map(|_| "***"))
            .finish()
    }
}

params! {
    /// A wallet the customer pays with.
    pub struct WalletInput {
        required {
            /// Wallet brand.
            brand: WalletBrand,
        }
        /// The customer's account in the brand's own form (cashtag, Papara number, account email). Stored masked.
        handle: String,
        /// Cash App's name for `handle`.
        cashtag: String,
    }
}

params! {
    /// A crypto asset and network the customer pays with.
    pub struct CryptoInput {
        required {
            /// Asset code, for example `usdc`.
            asset: String,
            /// Network, for example `solana`.
            network: String,
        }
        /// Address the customer pays from, when known.
        payer_address: String,
        /// Where an overpay return or a refund goes.
        refund_address: String,
    }
}
