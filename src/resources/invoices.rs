//! Invoices: create drafts, edit their lines, finalize them and mark them paid, uncollectible or void.
//!
//! Subscriptions create their own invoices; these calls also bill one-off amounts.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Invoices: `create`, `retrieve`, `list`, `update`, `delete`, `finalize`, `mark_paid`,
    /// `mark_uncollectible`, `void` and `lines()`.
    pub fn invoices(&self) -> Invoices<'_> {
        Invoices { http: self.http() }
    }
}

/// The invoices API. Get it with [`Client::invoices`].
#[derive(Debug, Clone, Copy)]
pub struct Invoices<'a> {
    http: &'a HttpClient,
}

impl<'a> Invoices<'a> {
    /// Line items of draft invoices.
    pub fn lines(&self) -> InvoiceLines<'a> {
        InvoiceLines { http: self.http }
    }

    /// Creates a draft invoice for a customer, with optional line items. `POST /v1/invoices`
    ///
    /// A platform-generated line type (`subscription`, `proration_credit`, `proration_debit`, `credit`, `usage`,
    /// `overage`) is refused with 400 and the error code `system_line_type_not_allowed`.
    pub fn create(&self, params: CreateInvoice) -> Call<Invoice> {
        let request =
            Request::post(&["v1", "invoices"]).query_param("account_id", params.account_id.as_deref()).json(&params);
        Call::data(self.http, request)
    }

    /// Returns one invoice with its lines. `GET /v1/invoices/{id}`
    pub fn retrieve(&self, invoice_id: &str) -> Call<Invoice> {
        Call::data(self.http, Request::get(&["v1", "invoices", invoice_id]))
    }

    /// Returns one page of invoices, newest first. `GET /v1/invoices`
    pub fn list(&self, params: ListInvoices) -> Call<Page<Invoice>> {
        Call::page(self.http, Request::get(&["v1", "invoices"]).query(&params))
    }

    /// Updates a draft invoice (description, collection behavior, metadata). `PATCH /v1/invoices/{id}`
    pub fn update(&self, invoice_id: &str, params: UpdateInvoice) -> Call<Invoice> {
        let request = Request::patch(&["v1", "invoices", invoice_id]).json(&UpdateBody { invoice: &params });
        Call::data(self.http, request)
    }

    /// Deletes a draft invoice. `DELETE /v1/invoices/{id}`
    ///
    /// The draft is voided and kept in the history; a credit applied to it goes back to the customer.
    pub fn delete(&self, invoice_id: &str) -> Call<()> {
        Call::empty(self.http, Request::delete(&["v1", "invoices", invoice_id]))
    }

    /// Moves a draft invoice to `open`. `POST /v1/invoices/{id}/finalize`
    pub fn finalize(&self, invoice_id: &str) -> Call<Invoice> {
        Call::data(self.http, Request::post(&["v1", "invoices", invoice_id, "finalize"]))
    }

    /// Marks an `open` or `uncollectible` invoice as `paid`, for a payment collected outside HSRCPay.
    /// `POST /v1/invoices/{id}/mark-paid`
    pub fn mark_paid(&self, invoice_id: &str) -> Call<Invoice> {
        Call::data(self.http, Request::post(&["v1", "invoices", invoice_id, "mark-paid"]))
    }

    /// Writes off an `open` invoice as `uncollectible`; it can still be paid or voided afterwards.
    /// `POST /v1/invoices/{id}/mark-uncollectible`
    pub fn mark_uncollectible(&self, invoice_id: &str) -> Call<Invoice> {
        Call::data(self.http, Request::post(&["v1", "invoices", invoice_id, "mark-uncollectible"]))
    }

    /// Voids a `draft`, `open` or `uncollectible` invoice. `POST /v1/invoices/{id}/void`
    pub fn void(&self, invoice_id: &str) -> Call<Invoice> {
        Call::data(self.http, Request::post(&["v1", "invoices", invoice_id, "void"]))
    }
}

/// The line items API of invoices. Get it with [`Invoices::lines`].
///
/// A refused line change carries a short code in [`Error::error_code`](crate::Error::error_code):
/// `invoice_not_draft` (409) when the invoice is no longer a draft, `system_line_not_removable` (409) when
/// removing a platform-generated line, `system_line_type_not_allowed` (400) when adding a platform-generated line
/// type.
#[derive(Debug, Clone, Copy)]
pub struct InvoiceLines<'a> {
    http: &'a HttpClient,
}

impl InvoiceLines<'_> {
    /// Adds a line item to a draft invoice. `POST /v1/invoices/{id}/lines`
    ///
    /// Refused with `invoice_not_draft` (409) when the invoice is not a draft, and with
    /// `system_line_type_not_allowed` (400) for a platform-generated line type.
    pub fn add(&self, invoice_id: &str, params: NewInvoiceLine) -> Call<InvoiceLineItem> {
        let request = Request::post(&["v1", "invoices", invoice_id, "lines"]).json(&params);
        Call::data(self.http, request)
    }

    /// Changes a line item of a draft invoice. `PATCH /v1/invoices/{id}/lines/{line_id}`
    ///
    /// Refused with `invoice_not_draft` (409) when the invoice is not a draft.
    pub fn update(&self, invoice_id: &str, line_id: &str, params: UpdateInvoiceLine) -> Call<InvoiceLineItem> {
        let request =
            Request::patch(&["v1", "invoices", invoice_id, "lines", line_id]).json(&UpdateLineBody { line: &params });
        Call::data(self.http, request)
    }

    /// Removes a line item from a draft invoice. `DELETE /v1/invoices/{id}/lines/{line_id}`
    ///
    /// Refused with `invoice_not_draft` (409) when the invoice is not a draft, and with
    /// `system_line_not_removable` (409) for a platform-generated line.
    pub fn remove(&self, invoice_id: &str, line_id: &str) -> Call<()> {
        Call::empty(self.http, Request::delete(&["v1", "invoices", invoice_id, "lines", line_id]))
    }
}

/// `PATCH /v1/invoices/{id}` takes the fields under `invoice`.
#[derive(Serialize)]
struct UpdateBody<'a> {
    invoice: &'a UpdateInvoice,
}

/// `PATCH /v1/invoices/{id}/lines/{line_id}` takes the fields under `line`.
#[derive(Serialize)]
struct UpdateLineBody<'a> {
    line: &'a UpdateInvoiceLine,
}

string_enum! {
    /// Status of an invoice.
    pub enum InvoiceStatus {
        /// Editable; not billed yet.
        Draft = "draft",
        /// Finalized and waiting for payment.
        Open = "open",
        /// Paid.
        Paid = "paid",
        /// Voided.
        Void = "void",
        /// Its payment window ended.
        Expired = "expired",
        /// Written off; can still be paid or voided.
        Uncollectible = "uncollectible",
    }
}

string_enum! {
    /// Why an invoice was created.
    pub enum InvoiceReason {
        /// Created by hand.
        Manual = "manual",
        /// First invoice of a subscription.
        SubscriptionCreate = "subscription_create",
        /// Renewal of a subscription.
        SubscriptionRenewal = "subscription_renewal",
        /// A change of a subscription.
        SubscriptionUpdate = "subscription_update",
        /// Proration of a subscription change.
        Proration = "proration",
        /// Closing invoice of a canceled subscription.
        SubscriptionCancellation = "subscription_cancellation",
    }
}

string_enum! {
    /// Type of an invoice line. Only `custom`, `discount` and `tax` can be added by hand; the platform
    /// generates the others.
    pub enum InvoiceLineType {
        /// A subscription item for one period.
        Subscription = "subscription",
        /// Credit for the unused part of a period after a change.
        ProrationCredit = "proration_credit",
        /// Charge for the rest of a period after a change.
        ProrationDebit = "proration_debit",
        /// A custom amount.
        Custom = "custom",
        /// A discount (negative amount).
        Discount = "discount",
        /// A tax.
        Tax = "tax",
        /// Customer credit applied to the invoice.
        Credit = "credit",
        /// Metered usage.
        Usage = "usage",
        /// Usage above an included amount.
        Overage = "overage",
    }
}

string_enum! {
    /// How an invoice is collected.
    pub enum CollectionBehavior {
        /// The saved payment method is charged.
        AutoCharge = "auto_charge",
        /// The invoice is emailed to the customer for payment.
        Email = "email",
        /// Nothing is sent or charged; the merchant collects it.
        Manual = "manual",
    }
}

/// A bill for a customer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Invoice {
    /// Invoice id.
    pub id: String,
    /// Account the invoice belongs to.
    pub account_id: String,
    /// The billed customer.
    pub customer_id: String,
    /// The subscription the invoice bills.
    #[serde(default)]
    pub subscription_id: Option<String>,
    /// Status of the invoice.
    pub status: InvoiceStatus,
    /// Why the invoice was created.
    pub reason: InvoiceReason,
    /// Currency of every amount.
    pub currency: Currency,
    /// Sum of the lines before tax, discounts and credit, in minor units.
    #[serde(default)]
    pub subtotal: i64,
    /// Tax in minor units.
    #[serde(default)]
    pub tax_amount: i64,
    /// Discounts in minor units.
    #[serde(default)]
    pub discount_amount: i64,
    /// Customer credit applied, in minor units.
    #[serde(default)]
    pub credit_amount: i64,
    /// Total in minor units.
    #[serde(default)]
    pub total: i64,
    /// Amount to collect, in minor units.
    #[serde(default)]
    pub amount_due: i64,
    /// Amount paid, in minor units.
    #[serde(default)]
    pub amount_paid: i64,
    /// Amount still to pay, in minor units.
    #[serde(default)]
    pub amount_remaining: i64,
    /// When the invoice is due, ISO 8601.
    #[serde(default)]
    pub due_at: Option<String>,
    /// When the invoice was finalized, ISO 8601.
    #[serde(default)]
    pub finalized_at: Option<String>,
    /// When the invoice was paid, ISO 8601.
    #[serde(default)]
    pub paid_at: Option<String>,
    /// When the invoice was voided, ISO 8601.
    #[serde(default)]
    pub voided_at: Option<String>,
    /// When the invoice expired, ISO 8601.
    #[serde(default)]
    pub expired_at: Option<String>,
    /// Token of the hosted invoice page.
    #[serde(default)]
    pub public_token: Option<String>,
    /// URL of the hosted invoice page.
    #[serde(default)]
    pub hosted_url: Option<String>,
    /// URL of the invoice PDF.
    #[serde(default)]
    pub pdf_url: Option<String>,
    /// Sequential invoice number, set at finalization.
    #[serde(default)]
    pub number: Option<String>,
    /// Description shown on the invoice.
    #[serde(default)]
    pub description: Option<String>,
    /// Per-invoice collection behavior; `None` falls back to the subscription, then the account settings.
    #[serde(default)]
    pub collection_behavior: Option<CollectionBehavior>,
    /// When the invoice became overdue, ISO 8601.
    #[serde(default)]
    pub overdue_at: Option<String>,
    /// Idempotency key the invoice was created with.
    #[serde(default)]
    pub idempotency_key: Option<String>,
    /// Billed-to details of the customer, frozen at finalization (`id`, `name`, `email`, `phone`, `country`,
    /// `external_reference`, `addresses`). `None` on a draft.
    #[serde(default)]
    pub customer_snapshot: Option<Value>,
    /// Metadata of the invoice.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the invoice was created, ISO 8601.
    pub created_at: String,
    /// When the invoice last changed, ISO 8601.
    pub updated_at: String,
    /// Line items of the invoice.
    #[serde(default)]
    pub lines: Vec<InvoiceLineItem>,
}

/// One line of an invoice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InvoiceLineItem {
    /// Line id.
    pub id: String,
    /// The invoice of the line.
    pub invoice_id: String,
    /// Type of the line.
    pub r#type: InvoiceLineType,
    /// Description of the line.
    pub description: String,
    /// Whole units; `None` on a metered line with fractional usage (read `quantity_decimal`).
    #[serde(default)]
    pub quantity: Option<i64>,
    /// Exact quantity of a metered line as a decimal string (up to 9 decimals); `None` on licensed lines.
    #[serde(default)]
    pub quantity_decimal: Option<String>,
    /// Price of one unit in minor units.
    #[serde(default)]
    pub unit_amount: Option<i64>,
    /// Amount of the line in minor units; negative on credits and discounts.
    pub amount: i64,
    /// Currency of the amounts.
    pub currency: Currency,
    /// The subscription the line bills.
    #[serde(default)]
    pub subscription_id: Option<String>,
    /// The subscription item the line bills.
    #[serde(default)]
    pub subscription_item_id: Option<String>,
    /// The billed price.
    #[serde(default)]
    pub price_id: Option<String>,
    /// Start of the billed period, ISO 8601.
    #[serde(default)]
    pub period_start: Option<String>,
    /// End of the billed period, ISO 8601.
    #[serde(default)]
    pub period_end: Option<String>,
    /// Usage and overage lines: the meter the quantity was read from.
    #[serde(default)]
    pub meter_id: Option<String>,
    /// Usage and overage lines: the billed quantity scaled by 10^9 (1.5 units is `1500000000`). Read
    /// `quantity_decimal` for the exact value.
    #[serde(default)]
    pub usage_quantity: Option<f64>,
    /// Usage and overage lines: start of the usage window, ISO 8601.
    #[serde(default)]
    pub usage_period_start: Option<String>,
    /// Usage and overage lines: end of the usage window, ISO 8601.
    #[serde(default)]
    pub usage_period_end: Option<String>,
    /// Metadata of the line.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the line was created, ISO 8601.
    pub created_at: String,
    /// When the line last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// A line given by hand: in `CreateInvoice::lines` and in `invoices().lines().add(..)`.
    pub struct NewInvoiceLine {
        required {
            /// Type of the line: `custom`, `discount` or `tax`. Other types are refused with
            /// `system_line_type_not_allowed`.
            r#type: InvoiceLineType,
            /// Description of the line.
            description: String,
            /// Amount of the line in minor units; negative for a discount.
            amount: i64,
            /// Currency of the amounts.
            currency: Currency,
        }
        /// Whole units. Defaults to 1.
        quantity: i64,
        /// Price of one unit in minor units.
        unit_amount: i64,
        /// The subscription the line belongs to.
        subscription_id: String,
        /// The subscription item the line belongs to.
        subscription_item_id: String,
        /// The price the line bills.
        price_id: String,
        /// Metadata of the line.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `invoices().create(..)`.
    pub struct CreateInvoice {
        required {
            /// The customer to bill.
            customer_id: String,
            /// Currency of every amount.
            currency: Currency,
        }
        query {
            /// Account to attach the invoice to. Defaults to the account of the API key.
            account_id: String,
        }
        /// The subscription the invoice bills.
        subscription_id: String,
        /// Why the invoice is created. Defaults to `manual`.
        reason: InvoiceReason,
        /// Description shown on the invoice.
        description: String,
        /// Metadata of the invoice.
        metadata: Metadata,
        /// Line items of the draft.
        lines: Vec<NewInvoiceLine>,
    }
}

params! {
    /// Filters of `invoices().list(..)`.
    pub struct ListInvoices {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only invoices of this customer.
        customer_id: String,
        /// Only invoices with this status.
        status: InvoiceStatus,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `invoices().update(..)`. Only a draft can be updated.
    pub struct UpdateInvoice {
        /// Description shown on the invoice; `None` removes it.
        description: Option<String>,
        /// Per-invoice collection behavior; `None` falls back to the subscription, then the account settings.
        collection_behavior: Option<CollectionBehavior>,
        /// Metadata of the invoice.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `invoices().lines().update(..)`.
    pub struct UpdateInvoiceLine {
        /// Type of the line.
        r#type: InvoiceLineType,
        /// Description of the line.
        description: String,
        /// Whole units.
        quantity: Option<i64>,
        /// Price of one unit in minor units; `None` removes it.
        unit_amount: Option<i64>,
        /// Amount of the line in minor units.
        amount: i64,
        /// Currency of the amounts.
        currency: Currency,
        /// The subscription the line belongs to; `None` removes it.
        subscription_id: Option<String>,
        /// The subscription item the line belongs to; `None` removes it.
        subscription_item_id: Option<String>,
        /// The price the line bills; `None` removes it.
        price_id: Option<String>,
        /// Metadata of the line.
        metadata: Metadata,
    }
}
