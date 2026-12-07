//! Subscriptions: bill a customer for one or more recurring prices, and change, cancel or resume them.

use serde::{Deserialize, Serialize};

use crate::http::{Call, HttpClient, Request};
use crate::invoices::CollectionBehavior;
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Subscriptions: `create`, `retrieve`, `list`, `update`, `cancel`, `resume` and `changes()`.
    pub fn subscriptions(&self) -> Subscriptions<'_> {
        Subscriptions { http: self.http() }
    }
}

/// The subscriptions API. Get it with [`Client::subscriptions`].
#[derive(Debug, Clone, Copy)]
pub struct Subscriptions<'a> {
    http: &'a HttpClient,
}

impl<'a> Subscriptions<'a> {
    /// Plan, quantity and item changes of subscriptions.
    pub fn changes(&self) -> SubscriptionChanges<'a> {
        SubscriptionChanges { http: self.http }
    }

    /// Creates a subscription with one to 20 recurring items that share one billing cadence.
    /// `POST /v1/subscriptions`
    pub fn create(&self, params: CreateSubscription) -> Call<Subscription> {
        let request = Request::post(&["v1", "subscriptions"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Returns one subscription with its items and dunning state. `GET /v1/subscriptions/{id}`
    pub fn retrieve(&self, subscription_id: &str) -> Call<Subscription> {
        Call::data(self.http, Request::get(&["v1", "subscriptions", subscription_id]))
    }

    /// Returns one page of subscriptions, optionally filtered by customer or status. `GET /v1/subscriptions`
    pub fn list(&self, params: ListSubscriptions) -> Call<Page<Subscription>> {
        Call::page(self.http, Request::get(&["v1", "subscriptions"]).query(&params))
    }

    /// Updates the payment method, metadata, collection behavior or days until due.
    /// `PATCH /v1/subscriptions/{id}`
    ///
    /// A new payment method on a subscription in dunning schedules an immediate retry with it.
    pub fn update(&self, subscription_id: &str, params: UpdateSubscription) -> Call<Subscription> {
        let request =
            Request::patch(&["v1", "subscriptions", subscription_id]).json(&UpdateBody { subscription: &params });
        Call::data(self.http, request)
    }

    /// Cancels a subscription immediately (the default) or at the end of the current period.
    /// `POST /v1/subscriptions/{id}/cancel`
    ///
    /// Automatic collection stops; open invoices stay open and payable until they are paid or voided with
    /// `invoices().void(..)`. `prorate` only applies to an immediate cancel; with `cancel_at_period_end` the API
    /// answers 400.
    pub fn cancel(&self, subscription_id: &str, params: CancelSubscription) -> Call<Subscription> {
        let request =
            Request::post(&["v1", "subscriptions", subscription_id, "cancel"]).json(&CancelBody { cancel: &params });
        Call::data(self.http, request)
    }

    /// Clears `cancel_at_period_end` on a subscription scheduled to cancel.
    /// `POST /v1/subscriptions/{id}/resume`
    pub fn resume(&self, subscription_id: &str) -> Call<Subscription> {
        Call::data(self.http, Request::post(&["v1", "subscriptions", subscription_id, "resume"]))
    }
}

/// The changes API of subscriptions. Get it with [`Subscriptions::changes`].
#[derive(Debug, Clone, Copy)]
pub struct SubscriptionChanges<'a> {
    http: &'a HttpClient,
}

impl SubscriptionChanges<'_> {
    /// Returns the applied, scheduled and canceled changes of a subscription, as a plain list (not a page).
    /// `GET /v1/subscriptions/{id}/changes`
    pub fn list(&self, subscription_id: &str) -> Call<Vec<SubscriptionChange>> {
        Call::data(self.http, Request::get(&["v1", "subscriptions", subscription_id, "changes"]))
    }

    /// Shows what a change would charge or credit right now, without applying it.
    /// `POST /v1/subscriptions/{id}/changes/preview`
    pub fn preview(&self, subscription_id: &str, params: ChangeSubscription) -> Call<SubscriptionChangePreview> {
        let request = Request::post(&["v1", "subscriptions", subscription_id, "changes", "preview"]).json(&params);
        Call::data(self.http, request)
    }

    /// Upgrades, downgrades, changes a quantity, or adds or removes an item.
    /// `POST /v1/subscriptions/{id}/changes`
    ///
    /// An immediate change is prorated right away. When it owes an amount it is invoiced first: with
    /// `pending_if_incomplete` (the default) it stays `pending_payment` until the invoice is paid and ends
    /// `expired` or `payment_failed` when it is not; with `allow_incomplete` it applies at once. A `period_end`
    /// change applies before the next renewal.
    pub fn schedule(&self, subscription_id: &str, params: ChangeSubscription) -> Call<SubscriptionChange> {
        let request = Request::post(&["v1", "subscriptions", subscription_id, "changes"]).json(&params);
        Call::data(self.http, request)
    }

    /// Cancels a change scheduled for the end of the period; other statuses answer 409.
    /// `POST /v1/subscriptions/{id}/changes/{change_id}/cancel`
    pub fn cancel(
        &self,
        subscription_id: &str,
        change_id: &str,
        params: CancelSubscriptionChange,
    ) -> Call<SubscriptionChange> {
        let request =
            Request::post(&["v1", "subscriptions", subscription_id, "changes", change_id, "cancel"]).json(&params);
        Call::data(self.http, request)
    }
}

/// `PATCH /v1/subscriptions/{id}` takes the fields under `subscription`.
#[derive(Serialize)]
struct UpdateBody<'a> {
    subscription: &'a UpdateSubscription,
}

/// `POST /v1/subscriptions/{id}/cancel` takes the fields under `cancel`.
#[derive(Serialize)]
struct CancelBody<'a> {
    cancel: &'a CancelSubscription,
}

string_enum! {
    /// Status of a subscription.
    pub enum SubscriptionStatus {
        /// Billing normally.
        Active = "active",
        /// In its trial period.
        Trialing = "trialing",
        /// Created but not started yet.
        Pending = "pending",
        /// A renewal payment failed and is being retried.
        PastDue = "past_due",
        /// Dunning ended with `mark_unpaid`: suspended, no new invoices until the open one is paid.
        Unpaid = "unpaid",
        /// Ended.
        Canceled = "canceled",
        /// The first payment has not succeeded yet.
        Incomplete = "incomplete",
        /// The first payment never succeeded.
        Expired = "expired",
    }
}

string_enum! {
    /// Status of a subscription item.
    pub enum SubscriptionItemStatus {
        /// Billed in the current period.
        Active = "active",
        /// Replaced by another item through a plan change.
        Replaced = "replaced",
        /// Removed from the subscription.
        Canceled = "canceled",
        /// Waiting for the payment of the change that added it.
        PendingActivation = "pending_activation",
        /// Added by a change that applies at the end of the period.
        Scheduled = "scheduled",
    }
}

string_enum! {
    /// Status of the dunning cycle of a subscription.
    pub enum DunningStatus {
        /// No failed payment is being retried.
        None = "none",
        /// Failed payments are being retried.
        Active = "active",
        /// Every retry was used.
        Exhausted = "exhausted",
    }
}

string_enum! {
    /// Kind of the last payment decline.
    pub enum PaymentDeclineType {
        /// Retryable: insufficient funds, issuer unavailable, timeouts.
        Soft = "soft",
        /// Not retryable with the same card: lost, stolen, closed or invalid card.
        Hard = "hard",
    }
}

string_enum! {
    /// What a subscription change does.
    pub enum SubscriptionChangeType {
        /// Replaces an item with another price.
        ReplaceItem = "replace_item",
        /// Adds an item.
        AddItem = "add_item",
        /// Removes an item.
        RemoveItem = "remove_item",
        /// Changes the quantity of an item.
        QuantityChange = "quantity_change",
    }
}

string_enum! {
    /// Status of a subscription change.
    pub enum SubscriptionChangeStatus {
        /// Not applied yet: waiting for its effective date, or for its proration invoice to be paid.
        PendingPayment = "pending_payment",
        /// Applied to the subscription.
        Applied = "applied",
        /// Its proration invoice failed; the subscription kept its items.
        PaymentFailed = "payment_failed",
        /// Its proration invoice stayed unpaid; the subscription kept its items.
        Expired = "expired",
        /// Canceled before it applied.
        Canceled = "canceled",
        /// Replaced by a later change.
        Superseded = "superseded",
    }
}

string_enum! {
    /// When a plan or quantity change takes effect.
    pub enum SubscriptionChangeTiming {
        /// Now, with proration for the rest of the current period.
        Immediate = "immediate",
        /// At the end of the current period, before it renews; nothing is prorated.
        PeriodEnd = "period_end",
    }
}

string_enum! {
    /// What an immediate change that owes a proration does before its invoice is paid.
    pub enum SubscriptionChangePaymentBehavior {
        /// The change waits for its invoice: applied once paid, ended when the invoice fails or expires.
        PendingIfIncomplete = "pending_if_incomplete",
        /// The change applies at once; the invoice is collected afterwards.
        AllowIncomplete = "allow_incomplete",
    }
}

string_enum! {
    /// How a mid-period change is prorated.
    pub enum ProrationBehavior {
        /// Nothing is prorated.
        None = "none",
        /// Prorations are added to the next invoice.
        CreateProrations = "create_prorations",
        /// Prorations are invoiced right away.
        AlwaysInvoice = "always_invoice",
    }
}

/// A customer billed for one or more recurring prices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Subscription {
    /// Subscription id.
    pub id: String,
    /// Account the subscription belongs to.
    pub account_id: String,
    /// The billed customer.
    pub customer_id: String,
    /// Payment method charged for renewals.
    #[serde(default)]
    pub payment_method_id: Option<String>,
    /// Currency of every item.
    pub currency: Currency,
    /// Status of the subscription.
    pub status: SubscriptionStatus,
    /// When the subscription started, ISO 8601.
    pub start_date: String,
    /// When the subscription ended, ISO 8601.
    #[serde(default)]
    pub end_date: Option<String>,
    /// Start of the trial, ISO 8601.
    #[serde(default)]
    pub trial_start_at: Option<String>,
    /// End of the trial, ISO 8601.
    #[serde(default)]
    pub trial_end_at: Option<String>,
    /// Renewals are aligned to this instant, ISO 8601.
    #[serde(default)]
    pub billing_cycle_anchor: Option<String>,
    /// How invoices are collected; `None` uses the account's billing settings.
    #[serde(default)]
    pub collection_behavior: Option<CollectionBehavior>,
    /// Days until an emailed invoice is due; `None` uses the account's billing settings.
    #[serde(default)]
    pub days_until_due: Option<i64>,
    /// When the customer was told that the trial ends, ISO 8601.
    #[serde(default)]
    pub trial_will_end_notified_at: Option<String>,
    /// The renewal the last reminder was sent for, ISO 8601.
    #[serde(default)]
    pub renewal_reminder_sent_for: Option<String>,
    /// Whether the subscription ends at the end of the current period.
    #[serde(default)]
    pub cancel_at_period_end: bool,
    /// When the subscription was canceled, ISO 8601.
    #[serde(default)]
    pub canceled_at: Option<String>,
    /// Why the subscription was canceled.
    #[serde(default)]
    pub canceled_reason: Option<String>,
    /// Metadata of the subscription.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the subscription was created, ISO 8601.
    pub created_at: String,
    /// When the subscription last changed, ISO 8601.
    pub updated_at: String,
    /// Items of the subscription, including replaced and canceled ones.
    #[serde(default)]
    pub items: Vec<SubscriptionItem>,
    /// Retry state after a failed payment.
    #[serde(default)]
    pub dunning_state: Option<SubscriptionDunningState>,
}

/// One recurring price of a subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscriptionItem {
    /// Item id.
    pub id: String,
    /// The subscription of the item.
    pub subscription_id: String,
    /// The billed price.
    pub price_id: String,
    /// Status of the item.
    pub status: SubscriptionItemStatus,
    /// Quantity of the price.
    pub quantity: i64,
    /// Start of the current period, ISO 8601.
    pub period_start: String,
    /// End of the current period, ISO 8601.
    pub period_end: String,
    /// The item that replaced this one.
    #[serde(default)]
    pub replaced_by_item_id: Option<String>,
    /// When the item was replaced, ISO 8601.
    #[serde(default)]
    pub replaced_at: Option<String>,
    /// When the item was canceled, ISO 8601.
    #[serde(default)]
    pub canceled_at: Option<String>,
    /// Why the item was canceled.
    #[serde(default)]
    pub canceled_reason: Option<String>,
    /// Metadata of the item.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the item was created, ISO 8601.
    pub created_at: String,
    /// When the item last changed, ISO 8601.
    pub updated_at: String,
}

/// Retry state of a subscription after a failed payment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscriptionDunningState {
    /// Dunning state id.
    pub id: String,
    /// The subscription in dunning.
    pub subscription_id: String,
    /// Status of the dunning cycle.
    pub status: DunningStatus,
    /// Retries made so far.
    #[serde(default)]
    pub attempt_count: u32,
    /// Retries allowed in this cycle.
    #[serde(default)]
    pub max_attempts: u32,
    /// When the next retry runs, ISO 8601.
    #[serde(default)]
    pub next_retry_at: Option<String>,
    /// When the last retry ran, ISO 8601.
    #[serde(default)]
    pub last_attempt_at: Option<String>,
    /// Failure code of the last attempt.
    #[serde(default)]
    pub last_failure_code: Option<String>,
    /// Kind of the last decline.
    #[serde(default)]
    pub last_decline_type: Option<PaymentDeclineType>,
    /// The unpaid invoice being retried.
    #[serde(default)]
    pub invoice_id: Option<String>,
    /// The payment of the last attempt.
    #[serde(default)]
    pub last_payment_id: Option<String>,
    /// When the dunning state was created, ISO 8601.
    pub created_at: String,
    /// When the dunning state last changed, ISO 8601.
    pub updated_at: String,
}

/// A plan, quantity or item change of a subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscriptionChange {
    /// Change id.
    pub id: String,
    /// The changed subscription.
    pub subscription_id: String,
    /// What the change does.
    pub change_type: SubscriptionChangeType,
    /// The item replaced, removed or re-quantified.
    #[serde(default)]
    pub old_item_id: Option<String>,
    /// Price before the change.
    #[serde(default)]
    pub old_price_id: Option<String>,
    /// Price after the change.
    #[serde(default)]
    pub new_price_id: Option<String>,
    /// Quantity before the change.
    #[serde(default)]
    pub old_quantity: Option<i64>,
    /// Quantity after the change.
    #[serde(default)]
    pub new_quantity: Option<i64>,
    /// When the change takes or took effect, ISO 8601.
    pub effective_at: String,
    /// When a change waiting for its proration invoice ends unpaid, ISO 8601.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// How the change is prorated.
    pub proration_behavior: ProrationBehavior,
    /// Prorated amount in minor units; negative for a credit.
    #[serde(default)]
    pub proration_amount: i64,
    /// What the change does before its proration invoice is paid.
    pub payment_behavior: SubscriptionChangePaymentBehavior,
    /// Currency of the amount.
    pub currency: Currency,
    /// The proration invoice of the change.
    #[serde(default)]
    pub invoice_id: Option<String>,
    /// Status of the change.
    pub status: SubscriptionChangeStatus,
    /// When the change was canceled, ISO 8601.
    #[serde(default)]
    pub canceled_at: Option<String>,
    /// Why the change was canceled.
    #[serde(default)]
    pub canceled_reason: Option<String>,
    /// The change that replaced this one.
    #[serde(default)]
    pub superseded_by_id: Option<String>,
    /// When the change was created, ISO 8601.
    pub created_at: String,
    /// When the change last changed, ISO 8601.
    pub updated_at: String,
}

/// What a change would charge or credit right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscriptionChangePreview {
    /// The subscription that would change.
    pub subscription_id: String,
    /// What the change does.
    pub change_type: SubscriptionChangeType,
    /// When the change would take effect, ISO 8601.
    pub effective_at: String,
    /// How the change would be prorated.
    pub proration_behavior: ProrationBehavior,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Minor units charged right away on a new invoice.
    pub amount_due_now: i64,
    /// Minor units added to the customer's credit balance and used on the next invoices.
    pub credit_amount: i64,
}

params! {
    /// One recurring item of `subscriptions().create(..)`.
    pub struct SubscriptionItemInput {
        required {
            /// The recurring price to bill.
            price_id: String,
        }
        /// Quantity of the price. Defaults to 1.
        quantity: u32,
        /// Metadata of the item.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `subscriptions().create(..)`.
    pub struct CreateSubscription {
        required {
            /// The customer to bill.
            customer_id: String,
            /// Currency of every item.
            currency: Currency,
            /// One to 20 recurring items that share one billing cadence.
            items: Vec<SubscriptionItemInput>,
        }
        query {
            /// Account to attach the subscription to. Defaults to the account of the API key.
            account_id: String,
        }
        /// Payment method charged for renewals.
        payment_method_id: String,
        /// Metadata of the subscription.
        metadata: Metadata,
        /// Trial length in days (1 to 730). Leave it out for no trial.
        trial_period_days: u32,
        /// Overrides the account's default collection behavior for the invoices of this subscription.
        collection_behavior: CollectionBehavior,
        /// Days until an emailed invoice is due (0 to 365).
        days_until_due: u32,
    }
}

params! {
    /// Filters of `subscriptions().list(..)`.
    pub struct ListSubscriptions {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only subscriptions of this customer.
        customer_id: String,
        /// Only subscriptions with this status.
        status: SubscriptionStatus,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `subscriptions().update(..)`.
    pub struct UpdateSubscription {
        /// Payment method charged for renewals; `None` removes it. Changing it while in dunning schedules an
        /// immediate retry with the new method.
        payment_method_id: Option<String>,
        /// Metadata of the subscription.
        metadata: Metadata,
        /// Collection behavior of the invoices; `None` falls back to the account's billing settings.
        collection_behavior: Option<CollectionBehavior>,
        /// Days until an emailed invoice is due (0 to 365); `None` falls back to the account's billing settings.
        days_until_due: Option<u32>,
    }
}

params! {
    /// Parameters of `subscriptions().cancel(..)`.
    pub struct CancelSubscription {
        /// End the subscription at the end of the current period instead of now. Defaults to false.
        cancel_at_period_end: bool,
        /// Why the subscription is canceled (up to 500 characters).
        canceled_reason: String,
        /// Immediate cancel only: credit the customer for the unused part of the paid period.
        prorate: bool,
    }
}

params! {
    /// A change of `subscriptions().changes().preview(..)` and `subscriptions().changes().schedule(..)`.
    pub struct ChangeSubscription {
        required {
            /// What the change does.
            change_type: SubscriptionChangeType,
        }
        /// The item being replaced, removed or re-quantified.
        item_id: String,
        /// The new price (add or replace).
        price_id: String,
        /// New quantity (1 to 1,000,000); defaults to 1 on add and to the current quantity on replace.
        quantity: u32,
        /// When the change takes effect. Defaults to `immediate`.
        timing: SubscriptionChangeTiming,
        /// Defaults to the account's billing settings. Ignored for period-end changes and during a trial.
        proration_behavior: ProrationBehavior,
        /// What an immediate change that owes money does before its invoice is paid. Defaults to
        /// `pending_if_incomplete`.
        payment_behavior: SubscriptionChangePaymentBehavior,
    }
}

params! {
    /// Parameters of `subscriptions().changes().cancel(..)`.
    pub struct CancelSubscriptionChange {
        /// Why the change is canceled (up to 500 characters).
        canceled_reason: String,
    }
}
