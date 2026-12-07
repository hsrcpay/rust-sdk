//! Checkout sessions: the hosted payment flow. Your server creates a session with a secret key; the payer's
//! page then drives it with a publishable key and the session `token` ([`PublicClient::checkout_sessions`]).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::http::{Call, HttpClient, Request};
use crate::payments::{AvailableMethod, NextAction, PaymentStatus};
use crate::prices::{PriceType, UsageType};
use crate::{Client, Currency, Metadata, Page, PublicClient};

impl Client {
    /// Checkout sessions: `create`, `retrieve`, `list`, `update`, `expire`, `search`.
    pub fn checkout_sessions(&self) -> CheckoutSessions<'_> {
        CheckoutSessions { http: self.http() }
    }
}

impl PublicClient {
    /// The hosted checkout steps: `retrieve_by_token`, `update_amount`, `prepare`.
    pub fn checkout_sessions(&self) -> PublicCheckoutSessions<'_> {
        PublicCheckoutSessions { http: self.http() }
    }
}

/// The checkout sessions API for a secret key. Get it with [`Client::checkout_sessions`].
#[derive(Debug, Clone, Copy)]
pub struct CheckoutSessions<'a> {
    http: &'a HttpClient,
}

impl CheckoutSessions<'_> {
    /// Creates a hosted checkout session. The result carries the `token` the payer's page needs.
    /// `POST /v1/checkout-sessions`
    ///
    /// Give either `line_items`, or both `amount` and `url`.
    pub fn create(&self, params: CreateCheckoutSession) -> Call<CheckoutSession> {
        let request = Request::post(&["v1", "checkout-sessions"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Returns one checkout session. `GET /v1/checkout-sessions/{id}`
    pub fn retrieve(&self, session_id: &str) -> Call<CheckoutSession> {
        Call::data(self.http, Request::get(&["v1", "checkout-sessions", session_id]))
    }

    /// Returns one page of checkout sessions. `GET /v1/checkout-sessions`
    pub fn list(&self, params: ListCheckoutSessions) -> Call<Page<CheckoutSession>> {
        Call::page(self.http, Request::get(&["v1", "checkout-sessions"]).query(&params))
    }

    /// Changes the status or metadata of a session before its payment is confirmed.
    /// `PUT /v1/checkout-sessions/{id}`
    pub fn update(&self, session_id: &str, params: UpdateCheckoutSession) -> Call<CheckoutSession> {
        let request = Request::put(&["v1", "checkout-sessions", session_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Expires a pending session now. `POST /v1/checkout-sessions/{id}/expire`
    pub fn expire(&self, session_id: &str) -> Call<CheckoutSession> {
        let request = Request::post(&["v1", "checkout-sessions", session_id, "expire"]);
        Call::data(self.http, request)
    }

    /// Searches the sessions of one account by id, token, payer email or payer name. Returns a plain list,
    /// not a page. `GET /v1/checkout-sessions/search`
    pub fn search(&self, params: SearchCheckoutSessions) -> Call<Vec<CheckoutSession>> {
        let request = Request::get(&["v1", "checkout-sessions", "search"]).query(&params);
        Call::data(self.http, request)
    }
}

/// The hosted checkout steps open to a publishable key. Get it with [`PublicClient::checkout_sessions`].
///
/// Every call is identified by the session token. The API accepts only a publishable key on these routes: a
/// secret key is refused with 403.
#[derive(Debug, Clone, Copy)]
pub struct PublicCheckoutSessions<'a> {
    http: &'a HttpClient,
}

impl PublicCheckoutSessions<'_> {
    /// Returns a session by its token, with what the hosted page needs to render it (`payment_methods`,
    /// `payment`). `GET /v1/checkout-sessions/token/{token}`
    pub fn retrieve_by_token(&self, token: &str) -> Call<CheckoutSession> {
        let request = Request::get(&["v1", "checkout-sessions", "token", token]);
        Call::data(self.http, request)
    }

    /// Sets the amount the payer chose, within the session bounds, and recomputes `final_amount`. Only for
    /// sessions whose `amount_mode` is `CUSTOMER_INPUT`; call it before `prepare`.
    /// `PATCH /v1/checkout-sessions/token/{token}/amount`
    pub fn update_amount(&self, token: &str, params: UpdateCheckoutAmount) -> Call<CheckoutSession> {
        let request = Request::patch(&["v1", "checkout-sessions", "token", token, "amount"]).json(&params);
        Call::data(self.http, request)
    }

    /// Stores the payer details, moves the session to `PROCESSING` and creates (or reuses) the payment to
    /// confirm with `payments().confirm(..)`. `POST /v1/checkout-sessions/token/{token}/prepare`
    pub fn prepare(&self, token: &str, params: PrepareCheckoutSession) -> Call<PreparedCheckout> {
        let request = Request::post(&["v1", "checkout-sessions", "token", token, "prepare"]).json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Lifecycle of a checkout session.
    pub enum CheckoutSessionStatus {
        /// Waiting for the payer.
        Pending = "PENDING",
        /// Prepared: a payment is being confirmed.
        Processing = "PROCESSING",
        /// Paid.
        Completed = "COMPLETED",
        /// Ran out of time.
        Expired = "EXPIRED",
        /// Cancelled.
        Cancelled = "CANCELLED",
        /// The payment failed.
        Failed = "FAILED",
    }
}

string_enum! {
    /// Where the amount of a checkout session or payment link comes from.
    pub enum AmountMode {
        /// A fixed amount.
        Fixed = "FIXED",
        /// The payer enters the amount within bounds.
        CustomerInput = "CUSTOMER_INPUT",
        /// The sum of catalog line items.
        LineItems = "LINE_ITEMS",
    }
}

string_enum! {
    /// Which addresses the hosted checkout asks for.
    pub enum CollectAddress {
        /// No address.
        None = "NONE",
        /// The billing address.
        Billing = "BILLING",
        /// Billing and shipping addresses.
        Both = "BOTH",
    }
}

string_enum! {
    /// What the payer sees after paying.
    pub enum AfterCompletionType {
        /// The hosted confirmation page.
        HostedPage = "HOSTED_PAGE",
        /// A custom message.
        Message = "MESSAGE",
        /// A redirect to a URL.
        Redirect = "REDIRECT",
    }
}

string_enum! {
    /// Input type of a custom field on the hosted checkout.
    pub enum CustomFieldType {
        /// Free text.
        Text = "TEXT",
        /// A number.
        Number = "NUMBER",
        /// A choice from a list.
        Dropdown = "DROPDOWN",
        /// A checkbox.
        Checkbox = "CHECKBOX",
    }
}

string_enum! {
    /// Where a line item comes from.
    pub enum LineItemSourceType {
        /// A custom line.
        Custom = "CUSTOM",
        /// A catalog price.
        ProductPrice = "PRODUCT_PRICE",
    }
}

string_enum! {
    /// Billing period unit in a line item's catalog snapshot. Upper case, unlike [`crate::prices::PriceInterval`].
    pub enum BillingInterval {
        /// Days.
        Day = "DAY",
        /// Weeks.
        Week = "WEEK",
        /// Months.
        Month = "MONTH",
        /// Years.
        Year = "YEAR",
    }
}

/// A hosted checkout session. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CheckoutSession {
    /// Session id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// The payment link the session was opened from.
    #[serde(default)]
    pub payment_link_id: Option<String>,
    /// Logo shown on the hosted page.
    #[serde(default)]
    pub business_logo_url: Option<String>,
    /// Business name shown on the hosted page.
    #[serde(default)]
    pub business_name: Option<String>,
    /// Lifecycle of the session.
    pub status: CheckoutSessionStatus,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Public token of the hosted checkout; the payer's page uses it with a publishable key.
    pub token: String,
    /// Where the amount comes from.
    pub amount_mode: AmountMode,
    /// Amount of a `FIXED` session.
    #[serde(default)]
    pub fixed_amount: Option<i64>,
    /// Lowest amount the payer may enter.
    #[serde(default)]
    pub customer_input_min: Option<i64>,
    /// Highest amount the payer may enter.
    #[serde(default)]
    pub customer_input_max: Option<i64>,
    /// Amount suggested to the payer.
    #[serde(default)]
    pub customer_input_preset: Option<i64>,
    /// Amount the payer entered.
    #[serde(default)]
    pub customer_entered_amount: Option<i64>,
    /// Amount to be paid.
    #[serde(default)]
    pub final_amount: Option<i64>,
    /// Which addresses are asked for.
    pub collect_address: CollectAddress,
    /// Whether the payer's name is asked for.
    pub collect_name: bool,
    /// Whether the payer's phone is asked for.
    pub collect_phone: bool,
    /// What the payer sees after paying.
    pub after_completion_type: AfterCompletionType,
    /// Redirect target for `REDIRECT`.
    #[serde(default)]
    pub after_completion_url: Option<String>,
    /// Message for `MESSAGE`.
    #[serde(default)]
    pub after_completion_message: Option<String>,
    /// Custom fields the hosted page asks for.
    #[serde(default)]
    pub custom_fields_schema: Option<Vec<CustomFieldSnapshot>>,
    /// Values the payer entered, by field key (texts, numbers or booleans).
    #[serde(default)]
    pub custom_fields_values: Option<Map<String, Value>>,
    /// Payer name.
    #[serde(default)]
    pub payer_name: Option<String>,
    /// Payer email.
    #[serde(default)]
    pub payer_email: Option<String>,
    /// Payer phone.
    #[serde(default)]
    pub payer_phone: Option<String>,
    /// Payer IP address.
    #[serde(default)]
    pub payer_ip_address: Option<String>,
    /// Payer browser user agent.
    #[serde(default)]
    pub payer_user_agent: Option<String>,
    /// Payer locale.
    #[serde(default)]
    pub payer_locale: Option<String>,
    /// Billing address the payer gave.
    #[serde(default)]
    pub billing_address: Option<Map<String, Value>>,
    /// Shipping address the payer gave.
    #[serde(default)]
    pub shipping_address: Option<Map<String, Value>>,
    /// The customer of the session.
    #[serde(default)]
    pub customer_id: Option<String>,
    /// The payment created by `prepare`.
    #[serde(default)]
    pub payment_id: Option<String>,
    /// When the session expires, ISO 8601.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// When the session completed, ISO 8601.
    #[serde(default)]
    pub completed_at: Option<String>,
    /// When the session was cancelled, ISO 8601.
    #[serde(default)]
    pub cancelled_at: Option<String>,
    /// When the session was created, ISO 8601.
    pub created_at: String,
    /// When the session last changed, ISO 8601.
    pub updated_at: String,
    /// Free-form metadata.
    #[serde(default)]
    pub metadata: Metadata,
    /// Line items, where the API loads them.
    #[serde(default)]
    pub line_items: Option<Vec<CheckoutSessionLineItem>>,
    /// Whether the session lives in the sandbox.
    #[serde(default)]
    pub sandbox_mode: Option<bool>,
    /// Hosted checkout reads only: method kinds the account can take for this session, in the order card,
    /// wallet, bank_debit, bank_transfer, crypto. Absent when the lookup failed.
    #[serde(default)]
    pub payment_method_types: Option<Vec<String>>,
    /// Hosted checkout reads only: the payment methods available, each once.
    #[serde(default)]
    pub payment_methods: Option<Vec<AvailableMethod>>,
    /// Hosted checkout reads only: the current payment of the session; null before `prepare`.
    #[serde(default)]
    pub payment: Option<CheckoutSessionPayment>,
}

/// One line of a checkout session. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CheckoutSessionLineItem {
    /// Line item id.
    pub id: String,
    /// The session.
    pub checkout_session_id: String,
    /// Custom line or catalog price.
    pub source_type: LineItemSourceType,
    /// Catalog product.
    #[serde(default)]
    pub product_id: Option<String>,
    /// Catalog price.
    #[serde(default)]
    pub price_id: Option<String>,
    /// Name shown to the payer.
    pub name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Amount per unit.
    pub unit_amount: i64,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Quantity.
    pub quantity: i64,
    /// `unit_amount` times `quantity`.
    pub subtotal: i64,
    /// Position in the list.
    #[serde(default)]
    pub display_order: Option<i64>,
    /// When the line was created, ISO 8601.
    pub created_at: String,
    /// Display snapshot of the catalog product and price, on hosted checkout reads; null for custom lines.
    #[serde(default)]
    pub catalog: Option<LineItemCatalog>,
}

/// Display snapshot of the catalog product and price a line item sells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LineItemCatalog {
    /// The product.
    #[serde(default)]
    pub product: Option<CatalogProductSnapshot>,
    /// The price.
    #[serde(default)]
    pub price: Option<CatalogPriceSnapshot>,
}

/// The product of a line item, as shown on hosted checkout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CatalogProductSnapshot {
    /// Product id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Image URLs.
    #[serde(default)]
    pub images: Vec<String>,
    /// Bullet points.
    #[serde(default)]
    pub marketing_features: Vec<String>,
    /// Unit name.
    #[serde(default)]
    pub unit_label: Option<String>,
    /// Public product page.
    #[serde(default)]
    pub url: Option<String>,
}

/// The price of a line item, as shown on hosted checkout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CatalogPriceSnapshot {
    /// Price id.
    pub id: String,
    /// One-time or recurring.
    pub r#type: PriceType,
    /// Billing period unit; null for one-time prices.
    #[serde(default)]
    pub interval: Option<BillingInterval>,
    /// Number of intervals between two bills.
    pub interval_count: i64,
    /// Licensed or metered.
    pub usage_type: UsageType,
    /// Free trial length in days.
    #[serde(default)]
    pub trial_period_days: Option<i64>,
}

/// A custom field the hosted checkout asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomFieldSnapshot {
    /// Key of the value in `custom_fields_values`.
    pub key: String,
    /// Label shown to the payer.
    pub label: String,
    /// Input type.
    pub r#type: CustomFieldType,
    /// Whether the payer must fill it in.
    pub required: bool,
    /// Placeholder text.
    #[serde(default)]
    pub placeholder: Option<String>,
    /// Position in the form.
    #[serde(default)]
    pub display_order: Option<i64>,
}

/// The current payment of a session, on hosted checkout reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CheckoutSessionPayment {
    /// Payment id.
    pub id: String,
    /// Status of the payment, such as `SUCCEEDED`.
    pub status: PaymentStatus,
    /// What the payer has to do next (3D Secure, a redirect, a QR code, a transfer), if anything.
    #[serde(default)]
    pub next_action: Option<NextAction>,
}

/// The result of `prepare`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PreparedCheckout {
    /// The session, now `PROCESSING`.
    pub checkout_session: CheckoutSession,
    /// The payment to confirm with `payments().confirm(..)`. The API sends it as stored, not in the shape of
    /// [`Payment`](crate::payments::Payment), so it is kept as JSON: read its `id`.
    pub payment: Value,
}

params! {
    /// A catalog price to sell in a checkout session.
    pub struct CheckoutLineItemInput {
        required {
            /// The price.
            price_id: String,
        }
        /// Quantity, at least 1. Defaults to 1.
        quantity: u32,
    }
}

params! {
    /// Parameters of `checkout_sessions().create(..)`. Give either `line_items`, or both `amount` and `url`.
    pub struct CreateCheckoutSession {
        required {
            /// Currency of the session.
            currency: Currency,
        }
        query {
            /// Owning account, sent as a query parameter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Existing customer to pre-fill.
        customer_id: String,
        /// Amount in minor units. Required unless `line_items` is given.
        amount: i64,
        /// Hosted page URL the payer opens. Required unless `line_items` is given.
        url: String,
        /// Catalog prices to sell. The total is their sum; a paid recurring price makes it a subscription.
        line_items: Vec<CheckoutLineItemInput>,
        /// Where the payer is sent after paying.
        success_url: String,
        /// Where the payer is sent when leaving.
        cancel_url: String,
        /// Redirect after completion or cancel.
        return_url: String,
        /// Free-form metadata, echoed on webhooks and receipts.
        metadata: Metadata,
        /// When the session expires, ISO 8601. Defaults to 10 minutes from now.
        expires_at: String,
    }
}

params! {
    /// Parameters of `checkout_sessions().update(..)`.
    pub struct UpdateCheckoutSession {
        /// New status.
        status: CheckoutSessionStatus,
        /// Free-form metadata.
        metadata: Metadata,
    }
}

params! {
    /// Filters of `checkout_sessions().list(..)`.
    pub struct ListCheckoutSessions {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}

params! {
    /// Parameters of `checkout_sessions().search(..)`. Both fields are required.
    pub struct SearchCheckoutSessions {
        required {
            /// Text matched against the session id, token, payer email and payer name.
            q: String,
            /// Account to search.
            account_id: String,
        }
    }
}

params! {
    /// Parameters of `checkout_sessions().update_amount(..)` on [`PublicClient`].
    pub struct UpdateCheckoutAmount {
        required {
            /// Amount the payer chose, minor units, within the session bounds.
            amount: i64,
        }
    }
}

params! {
    /// What the payer entered on the hosted page.
    pub struct CheckoutPayer {
        /// Name.
        name: String,
        /// Email.
        email: String,
        /// Phone.
        phone: String,
        /// Locale, such as `tr-TR`.
        locale: String,
        /// Billing address; `None` sends null.
        billing_address: Option<Map<String, Value>>,
        /// Shipping address; `None` sends null.
        shipping_address: Option<Map<String, Value>>,
        /// Custom field values by key.
        custom_fields_values: Map<String, Value>,
    }
}

params! {
    /// Parameters of `checkout_sessions().prepare(..)` on [`PublicClient`].
    pub struct PrepareCheckoutSession {
        /// What the payer entered.
        payer: CheckoutPayer,
    }
}
