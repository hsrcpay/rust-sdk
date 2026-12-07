//! Reports: payment volume per currency and CSV exports of payments, refunds and disputes.
//!
//! Ranges are whole UTC days given as `YYYY-MM-DD`, both ends included, at most 366 days. Without `from` and
//! `to` a report covers the 30 days ending today.

use serde::{Deserialize, Serialize};

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency};

impl Client {
    /// Reports: `payments_summary` and `export`.
    pub fn reports(&self) -> Reports<'_> {
        Reports { http: self.http() }
    }
}

/// The reports API. Get it with [`Client::reports`].
#[derive(Debug, Clone, Copy)]
pub struct Reports<'a> {
    http: &'a HttpClient,
}

impl Reports<'_> {
    /// Returns collected volume, completed refunds and disputes per currency, with a zero-filled daily series. A
    /// range longer than 366 days fails with 400 `report_range_too_long`. `GET /v1/reports/payments-summary`
    pub fn payments_summary(&self, params: GetPaymentsSummary) -> Call<PaymentsSummary> {
        Call::data(self.http, Request::get(&["v1", "reports", "payments-summary"]).query(&params))
    }

    /// Returns one dataset created in the range as CSV text. Amounts are minor units, times ISO 8601 UTC. A range
    /// with more than 20000 rows fails with 400 `report_too_large`. `POST /v1/reports/export`
    pub fn export(&self, params: ExportReport) -> Call<ReportExport> {
        let request = Request::post(&["v1", "reports", "export"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// A dataset that can be exported.
    pub enum ReportType {
        /// Payments.
        Payments = "payments",
        /// Refunds.
        Refunds = "refunds",
        /// Disputes.
        Disputes = "disputes",
    }
}

/// Volume, refunds and disputes per currency over a range of UTC days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentsSummary {
    /// First day of the range, `YYYY-MM-DD` UTC.
    pub start: String,
    /// Last day of the range, included, `YYYY-MM-DD` UTC.
    pub end: String,
    /// One summary per currency.
    #[serde(default)]
    pub currencies: Vec<ReportCurrencySummary>,
}

/// Money in one currency over the range. All amounts are minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReportCurrencySummary {
    /// Currency of the amounts.
    pub currency: Currency,
    /// Collected volume.
    pub gross_volume: i64,
    /// Number of collected payments.
    pub payment_count: u64,
    /// Amount of completed refunds.
    pub refunded_amount: i64,
    /// Number of completed refunds.
    pub refund_count: u64,
    /// Amount under dispute.
    pub disputed_amount: i64,
    /// Number of disputes.
    pub dispute_count: u64,
    /// Amount of lost disputes.
    pub dispute_lost_amount: i64,
    /// `gross_volume` minus `refunded_amount` minus `dispute_lost_amount`.
    pub net_volume: i64,
    /// One point per UTC day of the range, zero-filled.
    #[serde(default)]
    pub series: Vec<ReportDailyPoint>,
}

/// One UTC day of a currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReportDailyPoint {
    /// The day, `YYYY-MM-DD` UTC.
    pub date: String,
    /// Collected volume, minor units.
    pub gross_volume: i64,
    /// Amount of completed refunds, minor units.
    pub refunded_amount: i64,
    /// Gross minus refunds, minor units.
    pub net_volume: i64,
    /// Number of collected payments.
    pub payment_count: u64,
}

/// A CSV export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReportExport {
    /// The exported dataset.
    pub r#type: ReportType,
    /// Suggested file name.
    pub filename: String,
    /// Media type of `content`, `text/csv`.
    pub content_type: String,
    /// The whole CSV document.
    pub content: String,
    /// Number of data rows.
    pub row_count: u64,
}

params! {
    /// Filters of `reports().payments_summary(..)`.
    pub struct GetPaymentsSummary {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// First UTC day, `YYYY-MM-DD`. Defaults to 30 days ending on `to`.
        from: String,
        /// Last UTC day, included, `YYYY-MM-DD`. Defaults to today.
        to: String,
        /// Only this currency.
        currency: Currency,
    }
}

params! {
    /// Parameters of `reports().export(..)`.
    pub struct ExportReport {
        required {
            /// The dataset to export.
            r#type: ReportType,
        }
        query {
            /// Account to read. Defaults to the account of the API key.
            account_id: String,
        }
        /// First UTC day, `YYYY-MM-DD`. Defaults to 30 days ending on `to`.
        from: String,
        /// Last UTC day, included, `YYYY-MM-DD`. Defaults to today.
        to: String,
        /// Only this currency.
        currency: Currency,
    }
}
