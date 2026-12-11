//! Products: the catalog of an account. Prices hang off a product (`products().prices()`), and so do the
//! feature values it grants (`products().features()`).

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::http::{Call, HttpClient, Request};
use crate::prices::{Price, PriceData, ProductPrices};
use crate::product_features::ProductFeatures;
use crate::{Client, Metadata, Page};

impl Client {
    /// Products: `create`, `retrieve`, `list`, `update`, `update_status`, `delete`, `usage`, plus the
    /// `prices()` and `features()` of a product.
    pub fn products(&self) -> Products<'_> {
        Products { http: self.http() }
    }
}

/// The products API. Get it with [`Client::products`].
#[derive(Debug, Clone, Copy)]
pub struct Products<'a> {
    http: &'a HttpClient,
}

impl<'a> Products<'a> {
    /// The prices of a product.
    pub fn prices(&self) -> ProductPrices<'a> {
        ProductPrices::new(self.http)
    }

    /// The feature values a product grants.
    pub fn features(&self) -> ProductFeatures<'a> {
        ProductFeatures::new(self.http)
    }

    /// Adds a product to the catalog, optionally with its default price, in one step. `POST /v1/products`
    pub fn create(&self, params: CreateProduct) -> Call<Product> {
        Call::data(self.http, Request::post(&["v1", "products"]).json(&params))
    }

    /// Returns one product with its prices and its default price. `GET /v1/products/{id}`
    pub fn retrieve(&self, product_id: &str) -> Call<Product> {
        Call::data(self.http, Request::get(&["v1", "products", product_id]))
    }

    /// Returns one page of products, newest first, with their prices. `GET /v1/products`
    pub fn list(&self, params: ListProducts) -> Call<Page<Product>> {
        Call::page(self.http, Request::get(&["v1", "products"]).query(&params))
    }

    /// Updates the catalog fields and the default price. Status changes go through `update_status`; the type
    /// never changes. `PUT /v1/products/{id}`
    pub fn update(&self, product_id: &str, params: UpdateProduct) -> Call<Product> {
        let request = Request::put(&["v1", "products", product_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Moves a product between active, inactive and archived. Archiving is terminal.
    /// `POST /v1/products/{id}/status`
    pub fn update_status(&self, product_id: &str, status: ProductStatus) -> Call<Product> {
        let request = Request::post(&["v1", "products", product_id, "status"]).json(&json!({ "status": status }));
        Call::data(self.http, request)
    }

    /// Deletes a product. Only works for a product without prices that nothing references; archive the
    /// others. `DELETE /v1/products/{id}`
    pub fn delete(&self, product_id: &str) -> Call<DeleteProductResult> {
        Call::data(self.http, Request::delete(&["v1", "products", product_id]))
    }

    /// Counts what references a product and says whether it can still be deleted.
    /// `GET /v1/products/{id}/usage`
    pub fn usage(&self, product_id: &str) -> Call<ProductUsage> {
        Call::data(self.http, Request::get(&["v1", "products", product_id, "usage"]))
    }
}

string_enum! {
    /// Lifecycle of a product.
    pub enum ProductStatus {
        /// Can be sold.
        Active = "active",
        /// Kept, but cannot be sold until made active again.
        Inactive = "inactive",
        /// Retired for good.
        Archived = "archived",
    }
}

string_enum! {
    /// Kind of product. Fixed at creation.
    pub enum ProductType {
        /// Anything that is not a physical good.
        Service = "service",
        /// A physical good: the shipping fields are allowed.
        Good = "good",
    }
}

/// An item of the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Product {
    /// Product id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Key unique per account, for looking the product up.
    pub lookup_key: String,
    /// Name shown to payers.
    pub name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Lifecycle of the product.
    pub status: ProductStatus,
    /// Whether `status` is `active`.
    pub active: bool,
    /// Service or good.
    pub r#type: ProductType,
    /// Free-form category.
    #[serde(default)]
    pub category: Option<String>,
    /// Image URLs.
    #[serde(default)]
    pub images: Vec<String>,
    /// Bullet points shown on checkout.
    #[serde(default)]
    pub marketing_features: Vec<MarketingFeature>,
    /// Package size and weight; goods only.
    #[serde(default)]
    pub package_dimensions: Option<PackageDimensions>,
    /// Whether the good is shipped; goods only.
    #[serde(default)]
    pub shippable: Option<bool>,
    /// Text shown on card statements.
    #[serde(default)]
    pub statement_descriptor: Option<String>,
    /// Tax code.
    #[serde(default)]
    pub tax_code: Option<String>,
    /// Unit name, such as `seat` or `GB`.
    #[serde(default)]
    pub unit_label: Option<String>,
    /// When config entitlements of several products merge, the highest value wins.
    #[serde(default)]
    pub entitlement_priority: i64,
    /// Public product page.
    #[serde(default)]
    pub url: Option<String>,
    /// Id of the default price.
    #[serde(default)]
    pub default_price_id: Option<String>,
    /// The default price, expanded.
    #[serde(default)]
    pub default_price: Option<Price>,
    /// Catalog metadata.
    #[serde(default)]
    pub metadata: Metadata,
    /// Prices of the product.
    #[serde(default)]
    pub prices: Vec<Price>,
    /// When the product was archived, ISO 8601.
    #[serde(default)]
    pub archived_at: Option<String>,
    /// When the product was created, ISO 8601.
    pub created_at: String,
    /// When the product last changed, ISO 8601.
    pub updated_at: String,
}

/// One bullet point shown on checkout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MarketingFeature {
    /// Text of the bullet point.
    pub name: String,
}

impl MarketingFeature {
    /// A bullet point with this text.
    pub fn new(name: impl Into<String>) -> Self {
        MarketingFeature { name: name.into() }
    }
}

/// Package size and weight of a good.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PackageDimensions {
    /// Height.
    pub height: f64,
    /// Length.
    pub length: f64,
    /// Weight.
    pub weight: f64,
    /// Width.
    pub width: f64,
}

impl PackageDimensions {
    /// Dimensions from their four values.
    pub fn new(height: f64, length: f64, weight: f64, width: f64) -> Self {
        PackageDimensions { height, length, weight, width }
    }
}

/// Result of `products().delete(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeleteProductResult {
    /// Whether the product was deleted.
    pub success: bool,
}

/// What references a product.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProductUsage {
    /// The product.
    pub product_id: String,
    /// Number of prices.
    pub prices: u64,
    /// Number of payments.
    pub payments: u64,
    /// Number of charges.
    pub charges: u64,
    /// Number of checkout session line items.
    pub checkout_session_line_items: u64,
    /// Number of payment link line items.
    pub payment_link_line_items: u64,
    /// Number of invoice line items.
    pub invoice_line_items: u64,
    /// False once anything references the product; archive it instead.
    pub deletable: bool,
}

params! {
    /// Parameters of `products().create(..)`.
    pub struct CreateProduct {
        required {
            /// Name shown to payers.
            name: String,
        }
        /// Owning account, sent in the body. Defaults to the account of the API key.
        account_id: String,
        /// Unique per account. Generated when left out.
        lookup_key: String,
        /// `Active` (default) or `Inactive`.
        status: ProductStatus,
        /// Service (default) or good. Fixed after creation.
        r#type: ProductType,
        /// Description.
        description: String,
        /// Free-form category.
        category: String,
        /// Up to 8 absolute https URLs.
        images: Vec<String>,
        /// Up to 15 bullet points shown on checkout.
        marketing_features: Vec<MarketingFeature>,
        /// Package size and weight; goods only.
        package_dimensions: PackageDimensions,
        /// Whether the good is shipped; goods only.
        shippable: bool,
        /// 5 to 22 Latin characters shown on card statements.
        statement_descriptor: String,
        /// Tax code.
        tax_code: String,
        /// Unit name, such as `seat` or `GB`; up to 12 characters.
        unit_label: String,
        /// When config entitlements of several products merge, the highest value wins.
        entitlement_priority: i64,
        /// Public product page.
        url: String,
        /// Flat scalar values only: up to 50 keys.
        metadata: Metadata,
        /// Creates the first price and makes it the default, together with the product.
        default_price_data: PriceData,
    }
}

params! {
    /// Parameters of `products().update(..)`. A field set to `None` is cleared.
    pub struct UpdateProduct {
        /// Unique per account.
        lookup_key: String,
        /// Name shown to payers.
        name: String,
        /// An active price of this product; `None` unsets the default.
        default_price_id: Option<String>,
        /// Description.
        description: Option<String>,
        /// Free-form category.
        category: Option<String>,
        /// Up to 8 absolute https URLs.
        images: Vec<String>,
        /// Up to 15 bullet points shown on checkout.
        marketing_features: Vec<MarketingFeature>,
        /// Package size and weight; goods only.
        package_dimensions: Option<PackageDimensions>,
        /// Whether the good is shipped; goods only.
        shippable: Option<bool>,
        /// 5 to 22 Latin characters shown on card statements.
        statement_descriptor: Option<String>,
        /// Tax code.
        tax_code: Option<String>,
        /// Unit name, such as `seat` or `GB`; up to 12 characters.
        unit_label: Option<String>,
        /// When config entitlements of several products merge, the highest value wins.
        entitlement_priority: i64,
        /// Public product page.
        url: Option<String>,
        /// Flat scalar values only: up to 50 keys.
        metadata: Metadata,
    }
}

params! {
    /// Filters of `products().list(..)`.
    pub struct ListProducts {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Only products with this status.
        status: ProductStatus,
        /// Only products of this type.
        r#type: ProductType,
        /// Only products in this category.
        category: String,
        /// Matches the id, name, lookup key or description.
        query: String,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}
