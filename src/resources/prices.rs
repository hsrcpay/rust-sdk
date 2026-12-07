//! Prices: what a product costs. Read them account-wide with `prices()`, manage them under their product with
//! `products().prices()`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Prices of the whole account: `list` and `retrieve`. Create and change prices with `products().prices()`.
    pub fn prices(&self) -> Prices<'_> {
        Prices { http: self.http() }
    }
}

/// The account-wide prices API. Get it with [`Client::prices`].
#[derive(Debug, Clone, Copy)]
pub struct Prices<'a> {
    http: &'a HttpClient,
}

impl Prices<'_> {
    /// Returns one page of the prices of the account, newest first. `GET /v1/prices`
    pub fn list(&self, params: ListPrices) -> Call<Page<Price>> {
        let lookup_keys = params.lookup_keys.as_ref().map(|keys| keys.join(","));
        let request = Request::get(&["v1", "prices"]).query(&params).query_param("lookup_keys", lookup_keys.as_deref());
        Call::page(self.http, request)
    }

    /// Returns one price. `GET /v1/prices/{id}`
    pub fn retrieve(&self, price_id: &str) -> Call<Price> {
        Call::data(self.http, Request::get(&["v1", "prices", price_id]))
    }
}

/// The prices of one product. Get it with `client.products().prices()`.
///
/// The product id identifies the account, so these methods take no `account_id`. Deleting a price is reserved
/// to the platform: archive it with `update_status(.., PriceStatus::Archived)` instead.
#[derive(Debug, Clone, Copy)]
pub struct ProductPrices<'a> {
    http: &'a HttpClient,
}

impl<'a> ProductPrices<'a> {
    pub(crate) fn new(http: &'a HttpClient) -> Self {
        ProductPrices { http }
    }

    /// Returns one page of the prices of a product, newest first. `GET /v1/products/{id}/prices`
    pub fn list(&self, product_id: &str, params: ListProductPrices) -> Call<Page<Price>> {
        let request = Request::get(&["v1", "products", product_id, "prices"]).query(&params);
        Call::page(self.http, request)
    }

    /// Adds a price to a product. Amount, currency, type and tiers can never change afterwards.
    /// `POST /v1/products/{id}/prices`
    pub fn create(&self, product_id: &str, params: CreatePrice) -> Call<Price> {
        let request = Request::post(&["v1", "products", product_id, "prices"]).json(&params);
        Call::data(self.http, request)
    }

    /// Returns one price of a product; 404 when the price belongs to another product.
    /// `GET /v1/products/{id}/prices/{price_id}`
    pub fn retrieve(&self, product_id: &str, price_id: &str) -> Call<Price> {
        let request = Request::get(&["v1", "products", product_id, "prices", price_id]);
        Call::data(self.http, request)
    }

    /// Updates the bookkeeping fields of a price. `PUT /v1/products/{id}/prices/{price_id}`
    ///
    /// Changing a fixed field (such as a different `meter_id`) is refused with status 400 and the bare body
    /// `{ "code": "immutable_field", "field": "..." }`: the error then has `error_code` `immutable_field` and
    /// the field name in `details.field`.
    pub fn update(&self, product_id: &str, price_id: &str, params: UpdatePrice) -> Call<Price> {
        let request = Request::put(&["v1", "products", product_id, "prices", price_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Moves a price between active and inactive, or archives it (terminal). The default price of a product
    /// must stay active. `POST /v1/products/{id}/prices/{price_id}/status`
    pub fn update_status(&self, product_id: &str, price_id: &str, status: PriceStatus) -> Call<Price> {
        let request = Request::post(&["v1", "products", product_id, "prices", price_id, "status"])
            .json(&json!({ "status": status }));
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Lifecycle of a price.
    pub enum PriceStatus {
        /// Can be sold.
        Active = "active",
        /// Kept, but cannot be sold until made active again.
        Inactive = "inactive",
        /// Retired for good.
        Archived = "archived",
    }
}

string_enum! {
    /// Whether a price is paid once or on a schedule.
    pub enum PriceType {
        /// Billed on a schedule.
        Recurring = "recurring",
        /// Paid once.
        OneTime = "one_time",
    }
}

string_enum! {
    /// Billing period unit of a recurring price.
    pub enum PriceInterval {
        /// Days.
        Day = "day",
        /// Weeks.
        Week = "week",
        /// Months.
        Month = "month",
        /// Years.
        Year = "year",
    }
}

string_enum! {
    /// Whether the amount includes tax.
    pub enum TaxBehavior {
        /// Tax is included in the amount.
        Include = "include",
        /// Tax is added on top of the amount.
        Exclude = "exclude",
        /// Not decided yet. Can be set once later.
        Unspecified = "unspecified",
    }
}

string_enum! {
    /// How the amount of a price is computed.
    pub enum BillingScheme {
        /// One amount per unit.
        PerUnit = "per_unit",
        /// Amounts from a tier table.
        Tiered = "tiered",
    }
}

string_enum! {
    /// How the quantity of a recurring price is known.
    pub enum UsageType {
        /// A quantity fixed in advance, such as seats.
        Licensed = "licensed",
        /// Usage reported through a meter.
        Metered = "metered",
    }
}

string_enum! {
    /// How the tiers of a tiered price apply.
    pub enum TiersMode {
        /// Each unit is priced by the tier it falls into.
        Graduated = "graduated",
        /// The tier reached by the total quantity prices every unit.
        Volume = "volume",
    }
}

string_enum! {
    /// How a fractional number of packages becomes a whole one.
    pub enum TransformQuantityRound {
        /// Round up.
        Up = "up",
        /// Round down.
        Down = "down",
    }
}

/// A price of a product. Amounts are in minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Price {
    /// Price id.
    pub id: String,
    /// The product this price belongs to.
    pub product_id: String,
    /// Key unique per account, for looking the price up.
    pub lookup_key: String,
    /// Internal nickname.
    pub name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Lifecycle of the price.
    pub status: PriceStatus,
    /// Whether `status` is `active`.
    pub active: bool,
    /// One-time or recurring.
    pub r#type: PriceType,
    /// Billing period unit; null for one-time prices.
    #[serde(default)]
    pub interval: Option<PriceInterval>,
    /// Number of intervals between two bills.
    pub interval_count: i64,
    /// Billing cadence; null for one-time prices.
    #[serde(default)]
    pub recurring: Option<PriceRecurring>,
    /// Unit amount in minor units. 0 for tiered and customer-chosen prices.
    pub amount: i64,
    /// Currency of the amounts.
    pub currency: Currency,
    /// Whether the amount includes tax.
    pub tax_behavior: TaxBehavior,
    /// Per unit or tiered.
    pub billing_scheme: BillingScheme,
    /// Licensed or metered.
    pub usage_type: UsageType,
    /// Meter of a metered price.
    #[serde(default)]
    pub meter_id: Option<String>,
    /// How the tiers apply; null unless tiered.
    #[serde(default)]
    pub tiers_mode: Option<TiersMode>,
    /// Tier table; null unless tiered.
    #[serde(default)]
    pub tiers: Option<Vec<PriceTier>>,
    /// Bounds of a payer-chosen amount; null unless the payer chooses.
    #[serde(default)]
    pub custom_unit_amount: Option<CustomUnitAmount>,
    /// Package pricing: how the quantity is divided before billing.
    #[serde(default)]
    pub transform_quantity: Option<TransformQuantity>,
    /// Free trial length in days.
    #[serde(default)]
    pub trial_period_days: Option<i64>,
    /// Catalog metadata.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the price was archived, ISO 8601.
    #[serde(default)]
    pub archived_at: Option<String>,
    /// When the price was created, ISO 8601.
    pub created_at: String,
    /// When the price last changed, ISO 8601.
    pub updated_at: String,
}

/// Billing cadence of a recurring price.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PriceRecurring {
    /// Billing period unit.
    pub interval: PriceInterval,
    /// Number of intervals between two bills.
    pub interval_count: i64,
    /// Licensed or metered.
    pub usage_type: UsageType,
    /// Free trial length in days.
    #[serde(default)]
    pub trial_period_days: Option<i64>,
}

/// One row of a tier table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PriceTier {
    /// Upper bound of the tier; null for the last tier.
    #[serde(default)]
    pub up_to: Option<i64>,
    /// Amount per unit in this tier, minor units.
    #[serde(default)]
    pub unit_amount: Option<i64>,
    /// Flat amount for the tier, minor units.
    #[serde(default)]
    pub flat_amount: Option<i64>,
}

/// Bounds of an amount the payer chooses, minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomUnitAmount {
    /// Lowest amount accepted.
    #[serde(default)]
    pub minimum: Option<i64>,
    /// Highest amount accepted.
    #[serde(default)]
    pub maximum: Option<i64>,
    /// Amount suggested to the payer.
    #[serde(default)]
    pub preset: Option<i64>,
}

/// Package pricing: the quantity is divided before billing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TransformQuantity {
    /// Units per package.
    pub divide_by: i64,
    /// How a fractional number of packages is rounded.
    pub round: TransformQuantityRound,
}

params! {
    /// One row of a tier table, for [`PriceData::tiers`] and [`CreatePrice::tiers`].
    pub struct PriceTierInput {
        required {
            /// Upper bound of the tier; `None` for the last tier.
            up_to: Option<i64>,
        }
        /// Amount per unit in this tier, minor units.
        unit_amount: i64,
        /// Flat amount for the tier, minor units.
        flat_amount: i64,
    }
}

params! {
    /// Bounds of an amount the payer chooses, minor units.
    pub struct CustomUnitAmountInput {
        /// Lowest amount accepted.
        minimum: i64,
        /// Highest amount accepted.
        maximum: i64,
        /// Amount suggested to the payer.
        preset: i64,
    }
}

params! {
    /// Package pricing: the quantity is divided before billing.
    pub struct TransformQuantityInput {
        required {
            /// Units per package.
            divide_by: i64,
            /// How a fractional number of packages is rounded.
            round: TransformQuantityRound,
        }
    }
}

params! {
    /// A new price, as `default_price_data` of `products().create(..)`.
    ///
    /// Structural rules (tiers, intervals, payer-chosen amounts) are checked by the API.
    pub struct PriceData {
        required {
            /// One-time or recurring.
            r#type: PriceType,
            /// Currency of the amounts.
            currency: Currency,
        }
        /// Unique per account. Generated when left out.
        lookup_key: String,
        /// Internal nickname. Defaults to the product name.
        name: String,
        /// Description.
        description: String,
        /// `Active` (default) or `Inactive`.
        status: PriceStatus,
        /// Billing period unit of a recurring price.
        interval: PriceInterval,
        /// Number of intervals between two bills.
        interval_count: i64,
        /// Unit amount in minor units. 0 for tiered or customer-chosen prices.
        amount: i64,
        /// Whether the amount includes tax.
        tax_behavior: TaxBehavior,
        /// Per unit or tiered.
        billing_scheme: BillingScheme,
        /// Licensed or metered.
        usage_type: UsageType,
        /// Required for metered usage and refused otherwise. Must be an active meter of the account.
        meter_id: String,
        /// How the tiers apply.
        tiers_mode: TiersMode,
        /// Tier table of a tiered price.
        tiers: Vec<PriceTierInput>,
        /// Lets the payer choose the amount (one-time prices only).
        custom_unit_amount: CustomUnitAmountInput,
        /// Package pricing.
        transform_quantity: TransformQuantityInput,
        /// Free trial length in days.
        trial_period_days: i64,
        /// Flat scalar values only: up to 50 keys.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `products().prices().create(..)`.
    ///
    /// Structural rules (tiers, intervals, payer-chosen amounts) are checked by the API.
    pub struct CreatePrice {
        required {
            /// One-time or recurring.
            r#type: PriceType,
            /// Currency of the amounts.
            currency: Currency,
        }
        /// Unique per account. Generated when left out.
        lookup_key: String,
        /// Internal nickname. Defaults to the product name.
        name: String,
        /// Description.
        description: String,
        /// `Active` (default) or `Inactive`.
        status: PriceStatus,
        /// Billing period unit of a recurring price.
        interval: PriceInterval,
        /// Number of intervals between two bills.
        interval_count: i64,
        /// Unit amount in minor units. 0 for tiered or customer-chosen prices.
        amount: i64,
        /// Whether the amount includes tax.
        tax_behavior: TaxBehavior,
        /// Per unit or tiered.
        billing_scheme: BillingScheme,
        /// Licensed or metered.
        usage_type: UsageType,
        /// Required for metered usage and refused otherwise. Must be an active meter of the account.
        meter_id: String,
        /// How the tiers apply.
        tiers_mode: TiersMode,
        /// Tier table of a tiered price.
        tiers: Vec<PriceTierInput>,
        /// Lets the payer choose the amount (one-time prices only).
        custom_unit_amount: CustomUnitAmountInput,
        /// Package pricing.
        transform_quantity: TransformQuantityInput,
        /// Free trial length in days.
        trial_period_days: i64,
        /// Flat scalar values only: up to 50 keys.
        metadata: Metadata,
        /// Makes this the default price of the product. Defaults to true when the product has none yet.
        set_as_default: bool,
    }
}

params! {
    /// Parameters of `products().prices().update(..)`. Only bookkeeping fields can change.
    pub struct UpdatePrice {
        /// Unique per account.
        lookup_key: String,
        /// Internal nickname.
        name: String,
        /// Description; `None` clears it.
        description: Option<String>,
        /// Can only be set once, while it is `unspecified`.
        tax_behavior: TaxBehavior,
        /// Fixed after creation: only the stored value is accepted, anything else is refused with
        /// `immutable_field`.
        meter_id: Option<String>,
        /// Flat scalar values only: up to 50 keys.
        metadata: Metadata,
    }
}

params! {
    /// Filters of `products().prices().list(..)`.
    pub struct ListProductPrices {
        /// Only prices with this status.
        status: PriceStatus,
        /// Only prices of this type.
        r#type: PriceType,
        /// Only prices in this currency.
        currency: Currency,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}

params! {
    /// Filters of `prices().list(..)`.
    pub struct ListPrices {
        query {
            /// Only prices with one of these lookup keys; at most 10. Sent comma separated.
            lookup_keys: Vec<String>,
        }
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Only prices of this product.
        product_id: String,
        /// Only prices with this status.
        status: PriceStatus,
        /// Only prices of this type.
        r#type: PriceType,
        /// Only prices in this currency.
        currency: Currency,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}
