//! Types shared by every resource.

use serde::{Deserialize, Serialize};

string_enum! {
    /// ISO 4217 currency of an amount.
    pub enum Currency {
        /// US dollar.
        Usd = "USD",
        /// Turkish lira.
        Try = "TRY",
        /// Euro.
        Eur = "EUR",
        /// Pound sterling.
        Gbp = "GBP",
    }
}

/// Free-form key-value data attached to a resource. The API accepts at most 100 keys.
pub type Metadata = serde_json::Map<String, serde_json::Value>;

/// One page of a list endpoint. Pages start at 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Page<T> {
    /// The items of this page.
    pub data: Vec<T>,
    /// Number of items across all pages.
    pub total: u64,
    /// Number of this page, starting at 1.
    pub page: u64,
    /// Page size that was applied.
    pub limit: u64,
    /// Number of pages.
    pub pages: u64,
}

impl<T> Page<T> {
    /// Whether a page comes after this one.
    pub fn has_next(&self) -> bool {
        self.page < self.pages
    }
}
