//! Customer credits: a customer's credit balance per currency, issued by hand or by proration and applied to
//! invoices. Reached with `client.customers().credits()`.
//!
//! This is money in a currency. The per-feature credits a customer spends on usage live in the entitlement credit
//! ledger, `customers().entitlements().credit_ledger()`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::customers::Customers;
use crate::http::{Call, HttpClient, Request};
use crate::{Currency, Metadata, Page};

impl<'a> Customers<'a> {
    /// The currency credit of a customer: `balance`, `transactions`, `issue`, `apply` and `adjust`.
    pub fn credits(&self) -> CustomerCredits<'a> {
        CustomerCredits { http: self.http }
    }
}

/// The customer credit API. Get it with [`Customers::credits`].
///
/// These calls take no `account_id`: the customer id already identifies the account.
#[derive(Debug, Clone, Copy)]
pub struct CustomerCredits<'a> {
    http: &'a HttpClient,
}

impl CustomerCredits<'_> {
    /// Returns one balance per currency the customer holds credit in. `GET /v1/customers/{id}/credits/balance`
    pub fn balance(&self, customer_id: &str) -> Call<Vec<CustomerCreditBalance>> {
        self.balance_with(customer_id, ListCreditBalances::new())
    }

    /// Returns the balances of a customer, filtered. `GET /v1/customers/{id}/credits/balance`
    pub fn balance_with(&self, customer_id: &str, params: ListCreditBalances) -> Call<Vec<CustomerCreditBalance>> {
        let request = Request::get(&["v1", "customers", customer_id, "credits", "balance"]).query(&params);
        Call::data(self.http, request)
    }

    /// Returns one page of credit transactions, newest first. `GET /v1/customers/{id}/credits/transactions`
    pub fn transactions(
        &self,
        customer_id: &str,
        params: ListCreditTransactions,
    ) -> Call<Page<CustomerCreditTransaction>> {
        let request = Request::get(&["v1", "customers", customer_id, "credits", "transactions"]).query(&params);
        Call::page(self.http, request)
    }

    /// Grants credit to a customer. `amount` must be positive. `POST /v1/customers/{id}/credits/issue`
    pub fn issue(&self, customer_id: &str, params: IssueCustomerCredit) -> Call<CustomerCreditTransaction> {
        let request = Request::post(&["v1", "customers", customer_id, "credits", "issue"]).json(&params);
        Call::data(self.http, request)
    }

    /// Applies available credit to a draft invoice of the customer, up to `max_amount` when given.
    /// `POST /v1/customers/{id}/credits/apply`
    pub fn apply(&self, customer_id: &str, params: ApplyCustomerCredit) -> Call<CustomerCreditTransaction> {
        let request = Request::post(&["v1", "customers", customer_id, "credits", "apply"]).json(&params);
        Call::data(self.http, request)
    }

    /// Corrects a balance up or down. `POST /v1/customers/{id}/credits/adjust`
    ///
    /// `amount` is non-zero and must not overdraw the balance.
    pub fn adjust(&self, customer_id: &str, params: AdjustCustomerCredit) -> Call<CustomerCreditTransaction> {
        let request = Request::post(&["v1", "customers", customer_id, "credits", "adjust"]).json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// What a credit transaction did.
    pub enum CustomerCreditTransactionType {
        /// Credit was granted.
        Issue = "ISSUE",
        /// Credit was applied to an invoice.
        Apply = "APPLY",
        /// The balance was corrected by hand.
        Adjust = "ADJUST",
    }
}

string_enum! {
    /// Why credit was issued or adjusted.
    pub enum CustomerCreditReason {
        /// A subscription was downgraded with proration.
        ProrationDowngrade = "PRORATION_DOWNGRADE",
        /// Unused time of a paid period, returned when a subscription was canceled with proration.
        ProrationCancellation = "PRORATION_CANCELLATION",
        /// Issued or adjusted by hand.
        Manual = "MANUAL",
        /// Applied to an invoice.
        InvoiceApply = "INVOICE_APPLY",
    }
}

/// The credit a customer holds in one currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomerCreditBalance {
    /// Balance id.
    pub id: String,
    /// Customer the balance belongs to.
    pub customer_id: String,
    /// Currency of the balance.
    pub currency: Currency,
    /// Balance in minor units. The API sends it as an integer string.
    #[serde(with = "integer_string")]
    pub amount: i64,
    /// When the balance was created, ISO 8601.
    pub created_at: String,
    /// When the balance last changed, ISO 8601.
    pub updated_at: String,
}

/// One movement of a customer's credit balance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomerCreditTransaction {
    /// Transaction id.
    pub id: String,
    /// Customer the transaction belongs to.
    pub customer_id: String,
    /// Balance the transaction moved.
    pub credit_balance_id: String,
    /// Currency of the amount.
    pub currency: Currency,
    /// Amount in minor units: positive for `ISSUE`, negative for `APPLY`, either sign for `ADJUST`. The API sends
    /// it as an integer string.
    #[serde(with = "integer_string")]
    pub amount: i64,
    /// What the transaction did.
    pub r#type: CustomerCreditTransactionType,
    /// Why the credit was issued or adjusted.
    #[serde(default)]
    pub reason: Option<CustomerCreditReason>,
    /// Subscription change the credit came from.
    #[serde(default)]
    pub subscription_change_id: Option<String>,
    /// Invoice the credit was applied to.
    #[serde(default)]
    pub invoice_id: Option<String>,
    /// Invoice line that carries the applied credit.
    #[serde(default)]
    pub invoice_line_item_id: Option<String>,
    /// Your key-value data.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the transaction was made, ISO 8601.
    pub created_at: String,
}

params! {
    /// Filter of `customers().credits().balance_with(..)`.
    pub struct ListCreditBalances {
        /// Only the balance in this currency.
        currency: Currency,
    }
}

params! {
    /// Filters of `customers().credits().transactions(..)`.
    pub struct ListCreditTransactions {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only transactions in this currency.
        currency: Currency,
        /// Only transactions of this type.
        r#type: CustomerCreditTransactionType,
    }
}

params! {
    /// Parameters of `customers().credits().issue(..)`.
    pub struct IssueCustomerCredit {
        required {
            /// Currency of the credit.
            currency: Currency,
            /// Positive amount in minor units.
            amount: i64,
            /// Why the credit is issued.
            reason: CustomerCreditReason,
        }
        /// Subscription change the credit comes from.
        subscription_change_id: String,
        /// Your key-value data.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `customers().credits().apply(..)`.
    pub struct ApplyCustomerCredit {
        required {
            /// Draft invoice of the customer to apply credit to.
            invoice_id: String,
        }
        /// Most credit to apply, in minor units.
        max_amount: i64,
    }
}

params! {
    /// Parameters of `customers().credits().adjust(..)`.
    pub struct AdjustCustomerCredit {
        required {
            /// Currency of the balance.
            currency: Currency,
            /// Non-zero amount in minor units: positive adds credit, negative removes it.
            amount: i64,
        }
        /// Why the balance is corrected. Defaults to `MANUAL`.
        reason: CustomerCreditReason,
        /// Your key-value data.
        metadata: Metadata,
    }
}

/// An integer the API sends as a string (a bigint on the server). A JSON number is read as well.
mod integer_string {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    use super::Value;

    pub(super) fn serialize<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) => text.trim().parse().map_err(D::Error::custom),
            Value::Number(number) => number.as_i64().ok_or_else(|| D::Error::custom("amount is not a whole number")),
            other => Err(D::Error::custom(format!("expected an integer string, got {other}"))),
        }
    }
}
