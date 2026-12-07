//! Billing settings: the account defaults that subscriptions and invoices follow when a call does not say
//! otherwise.

use serde::{Deserialize, Serialize};

use crate::Client;
use crate::http::{Call, HttpClient, Request};
use crate::invoices::CollectionBehavior;
use crate::subscriptions::ProrationBehavior;

impl Client {
    /// Billing settings: `retrieve` and `update`.
    pub fn billing_settings(&self) -> BillingSettingsApi<'_> {
        BillingSettingsApi { http: self.http() }
    }
}

/// The billing settings API. Get it with [`Client::billing_settings`].
#[derive(Debug, Clone, Copy)]
pub struct BillingSettingsApi<'a> {
    http: &'a HttpClient,
}

impl BillingSettingsApi<'_> {
    /// Returns the billing settings of the account of the API key. `GET /v1/billing/settings`
    pub fn retrieve(&self) -> Call<BillingSettings> {
        self.retrieve_with(RetrieveBillingSettings::new())
    }

    /// Returns the billing settings of an account. `GET /v1/billing/settings`
    pub fn retrieve_with(&self, params: RetrieveBillingSettings) -> Call<BillingSettings> {
        Call::data(self.http, Request::get(&["v1", "billing", "settings"]).query(&params))
    }

    /// Changes the billing settings and returns all of them. `PATCH /v1/billing/settings`
    ///
    /// A partial patch: sections left out keep their current value.
    pub fn update(&self, params: UpdateBillingSettings) -> Call<BillingSettings> {
        let request = Request::patch(&["v1", "billing", "settings"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// What happens when every dunning retry failed.
    pub enum DunningEndAction {
        /// Cancel the subscription and mark the open invoice uncollectible.
        Cancel = "cancel",
        /// Keep the subscription but suspend it (`unpaid`): no new invoices until the open one is paid.
        MarkUnpaid = "mark_unpaid",
        /// Stop retrying and leave the subscription `past_due`.
        KeepPastDue = "keep_past_due",
    }
}

string_enum! {
    /// What happens when a trial ends without a saved payment method.
    pub enum TrialEndAction {
        /// Cancel the subscription.
        Cancel = "cancel",
        /// Convert to a paid period and send the first invoice for payment.
        CreateInvoice = "create_invoice",
    }
}

/// The billing defaults of an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BillingSettings {
    /// How invoices are collected.
    pub collection: CollectionSettings,
    /// Retries after a failed payment.
    pub dunning: DunningSettings,
    /// Trial behavior.
    pub trial: TrialSettings,
    /// Renewal reminders.
    pub renewal: RenewalSettings,
    /// Proration of plan changes.
    pub proration: ProrationSettings,
    /// Invoice numbering.
    pub invoice: InvoiceSettings,
    /// Billing emails sent to customers.
    pub customer_emails: CustomerEmailSettings,
}

/// How invoices are collected unless a subscription or invoice overrides it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CollectionSettings {
    /// Default collection behavior.
    pub default_behavior: CollectionBehavior,
    /// Due date of emailed invoices, in days after finalization.
    pub days_until_due: u32,
}

/// Retries after a failed payment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DunningSettings {
    /// Days to wait before each retry; the length is the retry count.
    #[serde(default)]
    pub retry_schedule_days: Vec<u32>,
    /// What happens when every retry failed.
    pub end_action: DunningEndAction,
    /// Whether hard declines (lost, stolen, closed card) are retried with the same card.
    #[serde(default)]
    pub retry_hard_declines: bool,
    /// Whether renewal invoices are still created while a subscription is past due.
    #[serde(default)]
    pub continue_renewals_while_past_due: bool,
}

/// Trial behavior.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TrialSettings {
    /// What happens when a trial ends without a saved payment method.
    pub end_without_payment_method: TrialEndAction,
    /// Days before the trial end to notify the customer; 0 disables the reminder.
    pub reminder_days_before: u32,
}

/// Renewal reminders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RenewalSettings {
    /// Days before a renewal to notify the customer; 0 disables. Only for periods of three months or more.
    pub reminder_days_before: u32,
}

/// Proration of plan changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProrationSettings {
    /// Used by a plan change that does not give `proration_behavior`.
    pub default_behavior: ProrationBehavior,
}

/// Invoice numbering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InvoiceSettings {
    /// Prefix of sequential invoice numbers, for example `INV` gives `INV-000042`.
    pub number_prefix: String,
}

/// Billing emails sent to the merchant's customers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomerEmailSettings {
    /// Master switch for every billing email.
    pub enabled: bool,
    /// Email when an invoice is sent for payment.
    pub invoice_sent: bool,
    /// Email when a payment fails.
    pub payment_failed: bool,
    /// Email receipt after a payment.
    pub receipt: bool,
    /// Email before a trial ends.
    pub trial_ending: bool,
    /// Email before a renewal.
    pub upcoming_renewal: bool,
    /// Email when a subscription is canceled.
    pub subscription_canceled: bool,
}

params! {
    /// Parameters of `billing_settings().retrieve_with(..)`.
    pub struct RetrieveBillingSettings {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `billing_settings().update(..)`. Every section is optional.
    pub struct UpdateBillingSettings {
        query {
            /// Account to update. Defaults to the account of the API key.
            account_id: String,
        }
        /// How invoices are collected.
        collection: CollectionSettingsUpdate,
        /// Retries after a failed payment.
        dunning: DunningSettingsUpdate,
        /// Trial behavior.
        trial: TrialSettingsUpdate,
        /// Renewal reminders.
        renewal: RenewalSettingsUpdate,
        /// Proration of plan changes.
        proration: ProrationSettingsUpdate,
        /// Invoice numbering.
        invoice: InvoiceSettingsUpdate,
        /// Billing emails sent to customers.
        customer_emails: CustomerEmailSettingsUpdate,
    }
}

params! {
    /// Changes of the `collection` section.
    pub struct CollectionSettingsUpdate {
        /// Default collection behavior.
        default_behavior: CollectionBehavior,
        /// Due date of emailed invoices, 0 to 365 days after finalization.
        days_until_due: u32,
    }
}

params! {
    /// Changes of the `dunning` section.
    pub struct DunningSettingsUpdate {
        /// Days to wait before each retry (up to 8 entries, each 1 to 60); the length is the retry count.
        retry_schedule_days: Vec<u32>,
        /// What happens when every retry failed.
        end_action: DunningEndAction,
        /// Whether hard declines are retried with the same card.
        retry_hard_declines: bool,
        /// Whether renewal invoices are still created while a subscription is past due.
        continue_renewals_while_past_due: bool,
    }
}

params! {
    /// Changes of the `trial` section.
    pub struct TrialSettingsUpdate {
        /// What happens when a trial ends without a saved payment method.
        end_without_payment_method: TrialEndAction,
        /// Days before the trial end to notify the customer (0 to 30); 0 disables the reminder.
        reminder_days_before: u32,
    }
}

params! {
    /// Changes of the `renewal` section.
    pub struct RenewalSettingsUpdate {
        /// Days before a renewal to notify the customer (0 to 60); 0 disables.
        reminder_days_before: u32,
    }
}

params! {
    /// Changes of the `proration` section.
    pub struct ProrationSettingsUpdate {
        /// Used by a plan change that does not give `proration_behavior`.
        default_behavior: ProrationBehavior,
    }
}

params! {
    /// Changes of the `invoice` section.
    pub struct InvoiceSettingsUpdate {
        /// 1 to 12 characters: an uppercase letter or digit, then uppercase letters, digits or `-`.
        number_prefix: String,
    }
}

params! {
    /// Changes of the `customer_emails` section.
    pub struct CustomerEmailSettingsUpdate {
        /// Master switch for every billing email.
        enabled: bool,
        /// Email when an invoice is sent for payment.
        invoice_sent: bool,
        /// Email when a payment fails.
        payment_failed: bool,
        /// Email receipt after a payment.
        receipt: bool,
        /// Email before a trial ends.
        trial_ending: bool,
        /// Email before a renewal.
        upcoming_renewal: bool,
        /// Email when a subscription is canceled.
        subscription_canceled: bool,
    }
}
