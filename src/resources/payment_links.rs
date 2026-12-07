//! Payment links: reusable links to the hosted checkout. Each time a link is opened, a fresh checkout session
//! is created.

use serde::{Deserialize, Serialize, Serializer};

use crate::checkout_sessions::{AfterCompletionType, AmountMode, CheckoutSession, CollectAddress, CustomFieldType};
use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Payment links: `create`, `retrieve`, `list`, `update`, `archive`, `open`, `stats`.
    pub fn payment_links(&self) -> PaymentLinks<'_> {
        PaymentLinks { http: self.http() }
    }
}

/// The payment links API. Get it with [`Client::payment_links`].
#[derive(Debug, Clone, Copy)]
pub struct PaymentLinks<'a> {
    http: &'a HttpClient,
}

impl PaymentLinks<'_> {
    /// Creates a payment link. `POST /v1/payment-links`
    ///
    /// `FIXED` needs `fixed_amount`; `CUSTOMER_INPUT` needs `customer_input_min` or `customer_input_max`;
    /// `LINE_ITEMS` takes no amount. `REDIRECT` needs `after_completion_url`, `MESSAGE` needs
    /// `after_completion_message`.
    pub fn create(&self, params: CreatePaymentLink) -> Call<PaymentLink> {
        let request = Request::post(&["v1", "payment-links"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Returns one payment link. `GET /v1/payment-links/{id}`
    pub fn retrieve(&self, payment_link_id: &str) -> Call<PaymentLink> {
        Call::data(self.http, Request::get(&["v1", "payment-links", payment_link_id]))
    }

    /// Returns one page of payment links. `GET /v1/payment-links`
    pub fn list(&self, params: ListPaymentLinks) -> Call<Page<PaymentLink>> {
        Call::page(self.http, Request::get(&["v1", "payment-links"]).query(&params))
    }

    /// Changes a payment link; at least one field must be set. `PATCH /v1/payment-links/{id}`
    pub fn update(&self, payment_link_id: &str, params: UpdatePaymentLink) -> Call<PaymentLink> {
        let request = Request::patch(&["v1", "payment-links", payment_link_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Archives a payment link: it stops new checkouts and stays readable.
    /// `POST /v1/payment-links/{id}/archive`
    pub fn archive(&self, payment_link_id: &str) -> Call<PaymentLink> {
        let request = Request::post(&["v1", "payment-links", payment_link_id, "archive"]);
        Call::data(self.http, request)
    }

    /// Creates a checkout session from a payment link and returns it with the URL to send the payer to.
    /// `POST /v1/payment-links/{id}/open`
    ///
    /// The link must be `ACTIVE`, not expired, and `FIXED` or `CUSTOMER_INPUT`; otherwise the API answers 422.
    pub fn open(&self, payment_link_id: &str, params: OpenPaymentLink) -> Call<OpenedPaymentLink> {
        let request = Request::post(&["v1", "payment-links", payment_link_id, "open"]).json(&params);
        Call::data(self.http, request)
    }

    /// Returns payment counts, the success rate, revenue per currency and the recent payments of a link.
    /// `GET /v1/payment-links/{id}/stats`
    pub fn stats(&self, payment_link_id: &str) -> Call<PaymentLinkStats> {
        let request = Request::get(&["v1", "payment-links", payment_link_id, "stats"]);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Lifecycle of a payment link.
    pub enum PaymentLinkStatus {
        /// Can be opened.
        Active = "ACTIVE",
        /// Cannot be opened until made active again.
        Inactive = "INACTIVE",
        /// Retired.
        Archived = "ARCHIVED",
        /// Past `expires_at`. Set by the platform only.
        Expired = "EXPIRED",
    }
}

/// An amount in minor units that the API reads as a decimal string. The SDK sends `29900` as `"29900"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringAmount(pub i64);

impl From<i64> for StringAmount {
    fn from(amount: i64) -> Self {
        StringAmount(amount)
    }
}

impl Serialize for StringAmount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// Reads an amount sent as a decimal string (or a number) into minor units.
mod amount_text {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn serialize<S: Serializer>(amount: &i64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(amount)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) => {
                text.trim().parse().map_err(|_| D::Error::custom(format!("invalid amount {text:?}")))
            }
            Value::Number(number) => number.as_i64().ok_or_else(|| D::Error::custom("amount must be a whole number")),
            other => Err(D::Error::custom(format!("invalid amount {other}"))),
        }
    }
}

/// A reusable link to the hosted checkout. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLink {
    /// Payment link id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Name.
    pub name: String,
    /// Lifecycle of the link.
    pub status: PaymentLinkStatus,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Where the amount comes from.
    pub amount_mode: AmountMode,
    /// Amount of a `FIXED` link.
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
    /// Which addresses are asked for.
    pub collect_address: CollectAddress,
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
    /// Until when the link can be opened, ISO 8601.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Free-form metadata.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the link was created, ISO 8601.
    pub created_at: String,
    /// When the link last changed, ISO 8601.
    pub updated_at: String,
    /// Line items, where the API loads them.
    #[serde(default)]
    pub line_items: Option<Vec<PaymentLinkLineItem>>,
    /// Custom fields, where the API loads them.
    #[serde(default)]
    pub custom_fields: Option<Vec<PaymentLinkCustomField>>,
}

/// One line of a payment link. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLinkLineItem {
    /// Line item id.
    pub id: String,
    /// The payment link.
    pub payment_link_id: String,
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
    /// Currency of the amount.
    pub currency: Currency,
    /// Quantity.
    pub quantity: i64,
    /// Position in the list.
    #[serde(default)]
    pub display_order: i64,
    /// When the line was created, ISO 8601.
    pub created_at: String,
}

/// A custom field the hosted checkout of a link asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLinkCustomField {
    /// Field id.
    pub id: String,
    /// The payment link.
    pub payment_link_id: String,
    /// Key of the value.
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
    pub display_order: i64,
}

/// The result of `open`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OpenedPaymentLink {
    /// The new checkout session.
    pub checkout_session: CheckoutSession,
    /// Hosted checkout URL to send the payer to.
    pub redirect_url: String,
}

/// Payment statistics of a payment link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLinkStats {
    /// The payment link.
    pub payment_link_id: String,
    /// Number of payments.
    pub total_payments: u64,
    /// Number of successful payments.
    pub successful_payments: u64,
    /// Number of failed payments.
    pub failed_payments: u64,
    /// Number of pending payments.
    pub pending_payments: u64,
    /// Share of successful payments.
    pub success_rate: f64,
    /// Revenue per currency.
    #[serde(default)]
    pub revenue_by_currency: Vec<PaymentLinkRevenue>,
    /// The most recent payments.
    #[serde(default)]
    pub recent_payments: Vec<PaymentLinkRecentPayment>,
}

/// Revenue of a payment link in one currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLinkRevenue {
    /// Currency code.
    pub currency: String,
    /// Revenue in minor units (sent by the API as a decimal string).
    #[serde(with = "amount_text")]
    pub amount_minor: i64,
}

/// A recent payment of a payment link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentLinkRecentPayment {
    /// Payment id.
    pub id: String,
    /// Amount in minor units (sent by the API as a decimal string).
    #[serde(with = "amount_text")]
    pub amount_minor: i64,
    /// Currency code.
    pub currency: String,
    /// Status of the payment.
    pub status: String,
    /// The checkout session of the payment.
    #[serde(default)]
    pub checkout_session_id: Option<String>,
    /// Who paid, as shown in the dashboard.
    #[serde(default)]
    pub customer_label: Option<String>,
    /// When the payment was created, ISO 8601.
    pub created_at: String,
}

params! {
    /// Parameters of `payment_links().create(..)`. Amounts are minor units, such as `29900i64` for 299.00.
    pub struct CreatePaymentLink {
        required {
            /// Name, 1 to 255 characters.
            name: String,
            /// Currency of the amounts.
            currency: Currency,
            /// Where the amount comes from.
            amount_mode: AmountMode,
        }
        query {
            /// Owning account, sent as a query parameter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Amount of a `FIXED` link. Required for `FIXED`, refused otherwise.
        fixed_amount: StringAmount,
        /// Lowest amount the payer may enter (`CUSTOMER_INPUT`).
        customer_input_min: StringAmount,
        /// Highest amount the payer may enter (`CUSTOMER_INPUT`).
        customer_input_max: StringAmount,
        /// Amount suggested to the payer (`CUSTOMER_INPUT`).
        customer_input_preset: StringAmount,
        /// Which addresses are asked for. Defaults to `NONE`.
        collect_address: CollectAddress,
        /// Whether the payer's phone is asked for. Defaults to false.
        collect_phone: bool,
        /// What the payer sees after paying. Defaults to `HOSTED_PAGE`.
        after_completion_type: AfterCompletionType,
        /// Redirect target; required for `REDIRECT`.
        after_completion_url: String,
        /// Message; required for `MESSAGE`.
        after_completion_message: String,
        /// Until when the link can be opened, ISO 8601, in the future.
        expires_at: String,
        /// Free-form metadata.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `payment_links().update(..)`. At least one field must be set.
    pub struct UpdatePaymentLink {
        /// Name, 1 to 255 characters.
        name: String,
        /// `ACTIVE`, `INACTIVE` or `ARCHIVED`. `EXPIRED` is set by the platform only.
        status: PaymentLinkStatus,
        /// Currency of the amounts.
        currency: Currency,
        /// Where the amount comes from.
        amount_mode: AmountMode,
        /// Amount of a `FIXED` link.
        fixed_amount: StringAmount,
        /// Lowest amount the payer may enter.
        customer_input_min: StringAmount,
        /// Highest amount the payer may enter.
        customer_input_max: StringAmount,
        /// Amount suggested to the payer.
        customer_input_preset: StringAmount,
        /// Which addresses are asked for.
        collect_address: CollectAddress,
        /// Whether the payer's phone is asked for.
        collect_phone: bool,
        /// What the payer sees after paying.
        after_completion_type: AfterCompletionType,
        /// Redirect target; `None` clears it.
        after_completion_url: Option<String>,
        /// Message; `None` clears it.
        after_completion_message: Option<String>,
        /// Until when the link can be opened, ISO 8601, in the future; `None` removes the limit.
        expires_at: Option<String>,
        /// Free-form metadata.
        metadata: Metadata,
    }
}

params! {
    /// Filters of `payment_links().list(..)`.
    pub struct ListPaymentLinks {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}

params! {
    /// Parameters of `payment_links().open(..)`.
    pub struct OpenPaymentLink {
        /// Origin of the hosted checkout app. Leave it out when the platform sets it.
        checkout_base_url: String,
    }
}
