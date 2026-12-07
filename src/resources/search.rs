//! Search: find customers, routing plans, providers or the account by a text.
//!
//! With a secret key, always name a category: without one the API also searches API keys and account members,
//! which a secret key may not read, and the whole search fails with 403.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Client;
use crate::http::{Call, HttpClient, Request};

impl Client {
    /// Search across the resources of an account.
    pub fn search(&self) -> Search<'_> {
        Search { http: self.http() }
    }
}

/// The search API. Get it with [`Client::search`].
#[derive(Debug, Clone, Copy)]
pub struct Search<'a> {
    http: &'a HttpClient,
}

impl Search<'_> {
    /// Returns the resources of one category that match `text` (at least 3 characters), as a plain list.
    /// `GET /v1/search/{query}`
    pub fn query(&self, text: &str, params: SearchParams) -> Call<Vec<SearchHit>> {
        Call::data(self.http, Request::get(&["v1", "search", text]).query(&params))
    }
}

string_enum! {
    /// What a search looks through.
    pub enum SearchCategory {
        /// Customers.
        Customer = "customer",
        /// The account itself.
        Account = "account",
        /// Payment providers of the catalog.
        PaymentProvider = "payment_provider",
        /// Routing plans.
        RoutingPlan = "routing_plan",
        /// Members of the account. Not open to API keys.
        AccountMembership = "account_membership",
        /// API keys of the account. Not open to API keys.
        ApiKey = "api_key",
    }
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchHit {
    /// The category the hit belongs to.
    pub resource: SearchCategory,
    /// Id of the resource. Payment providers have an `identifier` in `fields` instead.
    #[serde(default)]
    pub id: Option<String>,
    /// The other fields of the resource. Their shape depends on `resource`.
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

params! {
    /// Parameters of `search().query(..)`.
    pub struct SearchParams {
        required {
            /// Account whose resources are searched. The API requires it, even with a secret key.
            account_id: String,
            /// What to search. Required with a secret key; see the module documentation.
            category: SearchCategory,
        }
    }
}
