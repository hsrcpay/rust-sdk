//! Entitlements: whether a customer may use a feature now, and the entitlements, grants and credit ledger of each
//! customer.
//!
//! `client.entitlements().check(..)` answers the runtime question. `client.customers().entitlements()` reads the
//! resolved entitlements of one customer and manages its grants and its per-feature credit ledger.
//!
//! Entitlement values (`effective`, a grant's `value`) and features are typed by the features API; here they are
//! kept as [`serde_json::Value`] in the shape the API documents, for example
//! `{ "type": "capacity", "limit": 5 }`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::customers::Customers;
use crate::features::{EntitlementValue, Feature};
use crate::http::{Call, HttpClient, Request};
use crate::{Client, Page};

impl Client {
    /// Entitlement checks: `check`.
    pub fn entitlements(&self) -> Entitlements<'_> {
        Entitlements { http: self.http() }
    }
}

impl<'a> Customers<'a> {
    /// The entitlements of a customer: `active`, plus `grants()` and `credit_ledger()`.
    pub fn entitlements(&self) -> CustomerEntitlements<'a> {
        CustomerEntitlements { http: self.http }
    }
}

/// The entitlement check API. Get it with [`Client::entitlements`].
#[derive(Debug, Clone, Copy)]
pub struct Entitlements<'a> {
    http: &'a HttpClient,
}

impl Entitlements<'_> {
    /// Answers whether a customer may use a feature now. `POST /v1/entitlements/check`
    ///
    /// Give exactly one of `customer_id` or `customer_external_reference`. `current_usage` is for capacity
    /// features only; metered checks read the platform's own usage and refuse it. With `consume: true` a passing
    /// check also records the credit consumption; it needs an `idempotency_key`, and repeating the key replays the
    /// first result and debits once.
    pub fn check(&self, params: CheckEntitlement) -> Call<EntitlementCheck> {
        let request = Request::post(&["v1", "entitlements", "check"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }
}

/// The entitlements of one customer. Get it with [`Customers::entitlements`].
#[derive(Debug, Clone, Copy)]
pub struct CustomerEntitlements<'a> {
    http: &'a HttpClient,
}

impl<'a> CustomerEntitlements<'a> {
    /// The entitlement grants of a customer: `list`, `create` and `revoke`.
    pub fn grants(&self) -> EntitlementGrants<'a> {
        EntitlementGrants { http: self.http }
    }

    /// The per-feature credit ledger of a customer: `list` and `adjust`.
    pub fn credit_ledger(&self) -> CreditLedger<'a> {
        CreditLedger { http: self.http }
    }

    /// Returns the effective entitlements of a customer, resolved from active subscriptions, product features and
    /// grants. Usage is not included; use `entitlements().check(..)` for that.
    /// `GET /v1/customers/{id}/active-entitlements`
    pub fn active(&self, customer_id: &str) -> Call<Vec<ActiveEntitlement>> {
        self.active_with(customer_id, ListActiveEntitlements::new())
    }

    /// Returns the effective entitlements of a customer, with options.
    /// `GET /v1/customers/{id}/active-entitlements`
    pub fn active_with(&self, customer_id: &str, params: ListActiveEntitlements) -> Call<Vec<ActiveEntitlement>> {
        let request = Request::get(&["v1", "customers", customer_id, "active-entitlements"]).query(&params);
        Call::data(self.http, request)
    }
}

/// The entitlement grants of one customer. Get it with [`CustomerEntitlements::grants`].
#[derive(Debug, Clone, Copy)]
pub struct EntitlementGrants<'a> {
    http: &'a HttpClient,
}

impl EntitlementGrants<'_> {
    /// Returns one page of grants, newest first. Revoked grants stay listed with `expires_at` set.
    /// `GET /v1/customers/{id}/entitlement-grants`
    pub fn list(&self, customer_id: &str, params: ListEntitlementGrants) -> Call<Page<EntitlementGrant>> {
        let request = Request::get(&["v1", "customers", customer_id, "entitlement-grants"]).query(&params);
        Call::page(self.http, request)
    }

    /// Grants a feature value to a customer outside any subscription.
    /// `POST /v1/customers/{id}/entitlement-grants`
    ///
    /// `mode` `add` (the default) combines with subscription entitlements; `replace` overrides them. A grant of a
    /// credit feature also writes a `GRANT` entry to the credit ledger.
    pub fn create(&self, customer_id: &str, params: CreateEntitlementGrant) -> Call<EntitlementGrant> {
        let request = Request::post(&["v1", "customers", customer_id, "entitlement-grants"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Ends a grant now by setting its `expires_at`. Revoking a revoked grant changes nothing.
    /// `DELETE /v1/customers/{id}/entitlement-grants/{grant_id}`
    pub fn revoke(&self, customer_id: &str, grant_id: &str) -> Call<EntitlementGrant> {
        self.revoke_with(customer_id, grant_id, RevokeEntitlementGrant::new())
    }

    /// Ends a grant now, with options. `DELETE /v1/customers/{id}/entitlement-grants/{grant_id}`
    pub fn revoke_with(
        &self,
        customer_id: &str,
        grant_id: &str,
        params: RevokeEntitlementGrant,
    ) -> Call<EntitlementGrant> {
        let request = Request::delete(&["v1", "customers", customer_id, "entitlement-grants", grant_id]).query(&params);
        Call::data(self.http, request)
    }
}

/// The per-feature credit ledger of one customer. Get it with [`CustomerEntitlements::credit_ledger`].
///
/// This is the balance of credit features, in feature units. The currency credit of a customer is
/// `customers().credits()`.
#[derive(Debug, Clone, Copy)]
pub struct CreditLedger<'a> {
    http: &'a HttpClient,
}

impl CreditLedger<'_> {
    /// Returns one page of ledger entries, newest first. `GET /v1/customers/{id}/credit-ledger`
    pub fn list(&self, customer_id: &str, params: ListCreditLedger) -> Call<Page<CreditLedgerEntry>> {
        let request = Request::get(&["v1", "customers", customer_id, "credit-ledger"]).query(&params);
        Call::page(self.http, request)
    }

    /// Corrects the balance of one credit feature. `POST /v1/customers/{id}/credit-ledger/adjustments`
    ///
    /// The SDK sends `amount` as given: one that is zero or not a signed decimal fails with 400
    /// `invalid_adjust_amount`. A negative amount draws on the spendable balance and is refused with
    /// `insufficient_credit` when it holds less. Repeating `idempotency_key` with the same amount returns the first result with `replayed: true`.
    pub fn adjust(&self, customer_id: &str, params: AdjustCreditLedger) -> Call<CreditAdjustment> {
        let request = Request::post(&["v1", "customers", customer_id, "credit-ledger", "adjustments"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Why a check was denied.
    pub enum EntitlementCheckCode {
        /// The customer has no entitlement to the feature.
        NotEntitled = "not_entitled",
        /// The capacity or metered limit is reached.
        LimitReached = "limit_reached",
        /// The rate limit is reached.
        RateLimited = "rate_limited",
        /// The credit balance is too low.
        InsufficientCredits = "insufficient_credits",
    }
}

string_enum! {
    /// A warning on a passing check.
    pub enum EntitlementWarning {
        /// Usage is above the limit and billed as overage.
        Overage = "overage",
        /// Usage is close to the limit.
        NearLimit = "near_limit",
    }
}

string_enum! {
    /// How a grant combines with subscription entitlements.
    pub enum GrantMode {
        /// Combines with subscription entitlements.
        Add = "add",
        /// Overrides every other source.
        Replace = "replace",
    }
}

string_enum! {
    /// Where an entitlement comes from.
    pub enum EntitlementSourceType {
        /// A subscription item.
        SubscriptionItem = "subscription_item",
        /// A grant.
        Grant = "grant",
    }
}

string_enum! {
    /// Type of a credit ledger entry.
    pub enum CreditLedgerEntryType {
        /// Credit was granted.
        Grant = "GRANT",
        /// Credit was spent.
        Consume = "CONSUME",
        /// Credit expired.
        Expire = "EXPIRE",
        /// Credit was carried into a new period.
        Rollover = "ROLLOVER",
        /// The balance was corrected by hand.
        Adjust = "ADJUST",
    }
}

/// The answer of an entitlement check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EntitlementCheck {
    /// Whether the customer may use the feature now.
    pub allowed: bool,
    /// Why the check was denied. Absent when allowed.
    #[serde(default)]
    pub code: Option<EntitlementCheckCode>,
    /// The effective entitlement value.
    #[serde(default)]
    pub effective: Option<EntitlementValue>,
    /// The usage the check was decided on.
    #[serde(default)]
    pub usage: Option<EntitlementUsage>,
    /// A warning on a passing check.
    #[serde(default)]
    pub warning: Option<EntitlementWarning>,
}

/// The usage an entitlement check was decided on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum EntitlementUsage {
    /// Capacity features: the `current_usage` the caller gave.
    Count(i64),
    /// Metered features: the usage of the period. Credit features: the spendable balance (after this check's
    /// debit, when one was made). A decimal string.
    Decimal(String),
    /// A shape this version of the SDK does not know yet.
    Other(Value),
}

/// The effective value of one feature for a customer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActiveEntitlement {
    /// The feature, as the features API returns it.
    pub feature: Feature,
    /// The effective entitlement value.
    pub effective: EntitlementValue,
    /// The sources the value was resolved from.
    #[serde(default)]
    pub sources: Vec<EntitlementSource>,
}

/// One source of an active entitlement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EntitlementSource {
    /// Kind of source.
    pub r#type: EntitlementSourceType,
    /// Id of the subscription item or grant.
    pub id: String,
    /// The value this source gives.
    pub value: EntitlementValue,
}

/// A feature value given to one customer outside their subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EntitlementGrant {
    /// Grant id.
    pub id: String,
    /// Account the grant belongs to.
    pub account_id: String,
    /// Customer the grant belongs to.
    pub customer_id: String,
    /// Feature granted.
    pub feature_id: String,
    /// The granted value.
    pub value: EntitlementValue,
    /// How the grant combines with subscription entitlements.
    pub mode: GrantMode,
    /// Why the grant was made.
    #[serde(default)]
    pub reason: Option<String>,
    /// When the grant starts, ISO 8601.
    pub starts_at: String,
    /// When the grant ends, ISO 8601. `None` means open-ended; a revoked grant has it set.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Who made the grant.
    #[serde(default)]
    pub created_by: Option<String>,
    /// When the grant was created, ISO 8601.
    pub created_at: String,
    /// When the grant last changed, ISO 8601.
    pub updated_at: String,
}

/// One entry of the append-only credit ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreditLedgerEntry {
    /// Entry id.
    pub id: String,
    /// Account the entry belongs to.
    pub account_id: String,
    /// Customer the entry belongs to.
    pub customer_id: String,
    /// Credit feature of the entry.
    pub feature_id: String,
    /// Type of the entry.
    pub r#type: CreditLedgerEntryType,
    /// Signed decimal string: positive for grants, rollovers and positive adjustments, negative for consumption
    /// and expiry.
    pub amount: String,
    /// Start of the period a per-period grant belongs to, ISO 8601.
    #[serde(default)]
    pub period_start: Option<String>,
    /// When the lot this entry opens stops being spendable, ISO 8601. `None` means no expiry.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Where the entry came from, for example `grant`, `entitlement_check` or `manual`.
    pub source_type: String,
    /// Lot id for consumption and expiry entries, source id for grants.
    #[serde(default)]
    pub source_id: Option<String>,
    /// Key that keeps the entry from being written twice.
    pub idempotency_key: String,
    /// When the entry was written, ISO 8601.
    pub created_at: String,
}

/// The result of a credit ledger adjustment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreditAdjustment {
    /// The entries written: one for a positive amount, one per lot drawn on for a negative amount.
    #[serde(default)]
    pub entries: Vec<CreditAdjustmentEntry>,
    /// Balance of the feature after the adjustment, as a decimal string.
    pub balance: String,
    /// Whether `idempotency_key` was already used and the first result is returned.
    #[serde(default)]
    pub replayed: bool,
}

/// One ledger entry written by an adjustment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreditAdjustmentEntry {
    /// Entry id.
    pub id: String,
    /// Signed decimal string.
    pub amount: String,
    /// Lot the entry draws on.
    #[serde(default)]
    pub source_id: Option<String>,
    /// Key of the entry.
    pub idempotency_key: String,
    /// When the entry was written, ISO 8601.
    pub created_at: String,
}

params! {
    /// Parameters of `entitlements().check(..)`. Give exactly one of `customer_id` or
    /// `customer_external_reference`.
    pub struct CheckEntitlement {
        required {
            /// Lookup key of the feature.
            lookup_key: String,
        }
        query {
            /// Account to check in. Defaults to the account of the API key.
            account_id: String,
        }
        /// Customer id.
        customer_id: String,
        /// Your own id of the customer, instead of `customer_id`.
        customer_external_reference: String,
        /// Units the customer wants to use. Defaults to 1.
        quantity: u64,
        /// Capacity features only: how many units are in use now.
        current_usage: u64,
        /// Records the credit consumption when the check passes. Needs `idempotency_key`.
        consume: bool,
        /// Required with `consume`. Repeating the key replays the first result and debits once.
        idempotency_key: String,
    }
}

params! {
    /// Options of `customers().entitlements().active_with(..)`.
    pub struct ListActiveEntitlements {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Filters of `customers().entitlements().grants().list(..)`.
    pub struct ListEntitlementGrants {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `customers().entitlements().grants().create(..)`.
    pub struct CreateEntitlementGrant {
        required {
            /// Feature to grant.
            feature_id: String,
            /// The value to grant. Its kind must match the feature's type.
            value: EntitlementValue,
        }
        query {
            /// Account of the customer. Defaults to the account of the API key.
            account_id: String,
        }
        /// How the grant combines with subscription entitlements. Defaults to `add`.
        mode: GrantMode,
        /// Why the grant is made.
        reason: String,
        /// When the grant starts, ISO 8601. Defaults to now.
        starts_at: String,
        /// When the grant ends, ISO 8601; must be after `starts_at`. Defaults to open-ended.
        expires_at: String,
    }
}

params! {
    /// Options of `customers().entitlements().grants().revoke_with(..)`.
    pub struct RevokeEntitlementGrant {
        /// Account of the customer. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Filters of `customers().entitlements().credit_ledger().list(..)`.
    pub struct ListCreditLedger {
        /// Page number, starting at 1.
        page: u32,
        /// Page size, up to 100. Defaults to 10.
        limit: u32,
        /// Only entries of the credit feature with this lookup key.
        feature: String,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `customers().entitlements().credit_ledger().adjust(..)`.
    pub struct AdjustCreditLedger {
        required {
            /// Lookup key of the credit feature.
            feature: String,
            /// Signed decimal string with at most 9 fractional digits, never zero. Negative draws on spendable
            /// lots.
            amount: String,
            /// Why the balance is corrected, 3 to 500 characters.
            reason: String,
            /// Letters, digits, `_` or `-`, up to 64. A repeat with the same amount returns the first result.
            idempotency_key: String,
        }
        query {
            /// Account of the customer. Defaults to the account of the API key.
            account_id: String,
        }
    }
}
