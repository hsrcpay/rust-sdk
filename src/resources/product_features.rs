//! Product features: the feature values a product grants, with optional overrides per price. Reached through
//! `client.products().features()`.

use serde::{Deserialize, Serialize};

use crate::features::EntitlementValue;
use crate::http::{Call, HttpClient, Request};

/// The features of one product. Get it with `client.products().features()`.
///
/// The product id identifies the account, so `account_id` is only needed to name another account.
#[derive(Debug, Clone, Copy)]
pub struct ProductFeatures<'a> {
    http: &'a HttpClient,
}

impl<'a> ProductFeatures<'a> {
    pub(crate) fn new(http: &'a HttpClient) -> Self {
        ProductFeatures { http }
    }

    /// Returns the product-level values and the per-price overrides of a product, in one list (not paginated).
    /// `GET /v1/products/{id}/features`
    pub fn list(&self, product_id: &str, params: ListProductFeatures) -> Call<Vec<ProductFeature>> {
        let request = Request::get(&["v1", "products", product_id, "features"]).query(&params);
        Call::data(self.http, request)
    }

    /// Attaches a feature to a product or changes its value; with `price_id`, sets an override for that price
    /// only. `PUT /v1/products/{id}/features/{feature_id}`
    pub fn set(&self, product_id: &str, feature_id: &str, params: SetProductFeature) -> Call<ProductFeature> {
        let request = Request::put(&["v1", "products", product_id, "features", feature_id])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Detaches a feature from a product, or only its override for one price when `price_id` is given.
    /// `DELETE /v1/products/{id}/features/{feature_id}`
    pub fn remove(&self, product_id: &str, feature_id: &str, params: RemoveProductFeature) -> Call<()> {
        let request = Request::delete(&["v1", "products", product_id, "features", feature_id]).query(&params);
        Call::empty(self.http, request)
    }
}

/// A feature attached to a product, or to one price of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProductFeature {
    /// Row id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// The product.
    pub product_id: String,
    /// `None`: the value applies to every price of the product. A price row wins for that price.
    #[serde(default)]
    pub price_id: Option<String>,
    /// The feature.
    pub feature_id: String,
    /// The value granted.
    pub value: EntitlementValue,
    /// When the row was created, ISO 8601.
    pub created_at: String,
    /// When the row last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// Parameters of `products().features().list(..)`.
    pub struct ListProductFeatures {
        /// Account of the product. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `products().features().set(..)`.
    pub struct SetProductFeature {
        required {
            /// The value to grant; its kind must match the feature type.
            value: EntitlementValue,
        }
        query {
            /// Account of the product, sent as a query parameter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Unset or `None`: the product-level value. A price id: an override for that price only.
        price_id: Option<String>,
    }
}

params! {
    /// Parameters of `products().features().remove(..)`.
    pub struct RemoveProductFeature {
        /// Account of the product. Defaults to the account of the API key.
        account_id: String,
        /// Removes the override of this price instead of the product-level value.
        price_id: String,
    }
}
