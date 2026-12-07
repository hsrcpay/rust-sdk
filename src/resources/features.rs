//! Features: the units that product features, entitlement grants and entitlements refer to. Features are never
//! deleted; archive them instead.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Metadata, Page};

impl Client {
    /// Features: `create`, `list`, `retrieve`, `update`, `archive`.
    pub fn features(&self) -> Features<'_> {
        Features { http: self.http() }
    }
}

/// The features API. Get it with [`Client::features`].
#[derive(Debug, Clone, Copy)]
pub struct Features<'a> {
    http: &'a HttpClient,
}

impl Features<'_> {
    /// Creates a feature. `type` and `meter_id` are fixed afterwards. `POST /v1/features`
    pub fn create(&self, params: CreateFeature) -> Call<Feature> {
        let request =
            Request::post(&["v1", "features"]).query_param("account_id", params.account_id.as_deref()).json(&params);
        Call::data(self.http, request)
    }

    /// Returns one page of features. Archived features are listed only when filtering on
    /// `FeatureStatus::Archived`. `GET /v1/features`
    pub fn list(&self, params: ListFeatures) -> Call<Page<Feature>> {
        Call::page(self.http, Request::get(&["v1", "features"]).query(&params))
    }

    /// Returns one feature. `GET /v1/features/{id}`
    pub fn retrieve(&self, feature_id: &str) -> Call<Feature> {
        self.retrieve_with(feature_id, FeatureScope::new())
    }

    /// Returns one feature of the given account. `GET /v1/features/{id}`
    pub fn retrieve_with(&self, feature_id: &str, params: FeatureScope) -> Call<Feature> {
        let request = Request::get(&["v1", "features", feature_id]).query(&params);
        Call::data(self.http, request)
    }

    /// Updates the name, description, aggregation or metadata of a feature. `PATCH /v1/features/{id}`
    ///
    /// `type` and `meter_id` are fixed: sending the stored value does nothing, a different value is refused
    /// with status 400 and the bare body `{ "code": "immutable_field", "field": "..." }` (the error then has
    /// `error_code` `immutable_field` and the field name in `details.field`).
    pub fn update(&self, feature_id: &str, params: UpdateFeature) -> Call<Feature> {
        let request = Request::patch(&["v1", "features", feature_id])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Archives a feature: it then produces no entitlements. Archiving an archived feature succeeds.
    /// `POST /v1/features/{id}/archive`
    pub fn archive(&self, feature_id: &str) -> Call<Feature> {
        self.archive_with(feature_id, FeatureScope::new())
    }

    /// Archives a feature of the given account. `POST /v1/features/{id}/archive`
    pub fn archive_with(&self, feature_id: &str, params: FeatureScope) -> Call<Feature> {
        let request = Request::post(&["v1", "features", feature_id, "archive"]).query(&params);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// Kind of feature. Fixed at creation; decides the shape of its [`EntitlementValue`].
    pub enum FeatureType {
        /// On or off.
        Boolean = "boolean",
        /// A configuration value.
        Config = "config",
        /// A number of units, such as seats.
        Capacity = "capacity",
        /// Usage allowance per period, measured by a meter.
        Metered = "metered",
        /// A rate limit.
        Rate = "rate",
        /// A credit balance.
        Credit = "credit",
    }
}

string_enum! {
    /// Lifecycle of a feature.
    pub enum FeatureStatus {
        /// In use.
        Active = "active",
        /// Retired: produces no entitlements.
        Archived = "archived",
    }
}

string_enum! {
    /// How several sources of one feature merge into one value.
    pub enum FeatureAggregation {
        /// On when any source is on.
        Any = "any",
        /// The source with the highest priority wins.
        Priority = "priority",
        /// All values together.
        Union = "union",
        /// The highest value.
        Max = "max",
        /// The lowest value.
        Min = "min",
        /// The sum of the values.
        Sum = "sum",
    }
}

string_enum! {
    /// Value shape of a `config` feature.
    pub enum FeatureConfigKind {
        /// Text.
        String = "string",
        /// Number.
        Number = "number",
        /// True or false.
        Boolean = "boolean",
        /// List of texts.
        StringList = "string_list",
    }
}

string_enum! {
    /// Period of a metered allowance or a credit grant.
    pub enum EntitlementPeriod {
        /// Per day.
        Day = "day",
        /// Per week.
        Week = "week",
        /// Per month.
        Month = "month",
    }
}

string_enum! {
    /// What happens when metered usage passes its limit.
    pub enum MeteredOnExceed {
        /// Refuse more usage.
        Block = "block",
        /// Bill the overage.
        Bill = "bill",
        /// Only notify.
        Notify = "notify",
    }
}

string_enum! {
    /// Window of a rate limit.
    pub enum RateWindow {
        /// Per second.
        Second = "second",
        /// Per minute.
        Minute = "minute",
        /// Per hour.
        Hour = "hour",
        /// Per day.
        Day = "day",
    }
}

string_enum! {
    /// When credits are granted.
    pub enum CreditGrant {
        /// Once.
        Once = "once",
        /// Every period.
        PerPeriod = "per_period",
    }
}

/// A unit that entitlements refer to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Feature {
    /// Feature id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Key unique per account: lowercase letters, digits, `_`, `.` or `-`.
    pub lookup_key: String,
    /// Display name.
    pub name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Kind of feature.
    pub r#type: FeatureType,
    /// How several sources merge.
    pub aggregation: FeatureAggregation,
    /// Value shape of a `config` feature.
    #[serde(default)]
    pub config_kind: Option<FeatureConfigKind>,
    /// Values a `config` feature may take (texts, numbers or booleans).
    #[serde(default)]
    pub allowed_values: Option<Vec<Value>>,
    /// Unit name of `capacity` and `credit` features.
    #[serde(default)]
    pub unit_label: Option<String>,
    /// Meter of `metered` and `credit` features.
    #[serde(default)]
    pub meter_id: Option<String>,
    /// Lifecycle of the feature.
    pub status: FeatureStatus,
    /// Free-form metadata.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the feature was created, ISO 8601.
    pub created_at: String,
    /// When the feature last changed, ISO 8601.
    pub updated_at: String,
}

/// The typed value a product feature or an entitlement grant carries. Its kind must match the feature type;
/// the API checks that.
///
/// Credit amounts, metered limits and thresholds are decimal strings (such as `"1000.5"`), never floats.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum EntitlementValue {
    /// A `boolean` feature: granted.
    Boolean,
    /// A `config` feature.
    Config(ConfigEntitlement),
    /// A `capacity` feature.
    Capacity(CapacityEntitlement),
    /// A `metered` feature.
    Metered(MeteredEntitlement),
    /// A `rate` feature.
    Rate(RateEntitlement),
    /// A `credit` feature.
    Credit(CreditEntitlement),
    /// A kind this version of the SDK does not know yet, kept as the API sent it.
    Unknown(Value),
}

/// Wire shape of the known kinds, tagged by `type`.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum TaggedValue<C, P, M, R, K> {
    Boolean,
    Config(C),
    Capacity(P),
    Metered(M),
    Rate(R),
    Credit(K),
}

const KNOWN_KINDS: [&str; 6] = ["boolean", "config", "capacity", "metered", "rate", "credit"];

impl Serialize for EntitlementValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        type Ref<'a> = TaggedValue<
            &'a ConfigEntitlement,
            &'a CapacityEntitlement,
            &'a MeteredEntitlement,
            &'a RateEntitlement,
            &'a CreditEntitlement,
        >;
        match self {
            EntitlementValue::Boolean => Ref::Boolean.serialize(serializer),
            EntitlementValue::Config(value) => Ref::Config(value).serialize(serializer),
            EntitlementValue::Capacity(value) => Ref::Capacity(value).serialize(serializer),
            EntitlementValue::Metered(value) => Ref::Metered(value).serialize(serializer),
            EntitlementValue::Rate(value) => Ref::Rate(value).serialize(serializer),
            EntitlementValue::Credit(value) => Ref::Credit(value).serialize(serializer),
            EntitlementValue::Unknown(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for EntitlementValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let known = value.get("type").and_then(Value::as_str).is_some_and(|kind| KNOWN_KINDS.contains(&kind));
        if !known {
            return Ok(EntitlementValue::Unknown(value));
        }
        type Owned =
            TaggedValue<ConfigEntitlement, CapacityEntitlement, MeteredEntitlement, RateEntitlement, CreditEntitlement>;
        Ok(match Owned::deserialize(value).map_err(D::Error::custom)? {
            TaggedValue::Boolean => EntitlementValue::Boolean,
            TaggedValue::Config(value) => EntitlementValue::Config(value),
            TaggedValue::Capacity(value) => EntitlementValue::Capacity(value),
            TaggedValue::Metered(value) => EntitlementValue::Metered(value),
            TaggedValue::Rate(value) => EntitlementValue::Rate(value),
            TaggedValue::Credit(value) => EntitlementValue::Credit(value),
        })
    }
}

/// Value of a `config` feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConfigEntitlement {
    /// A text, number, boolean or list of texts, matching the feature's `config_kind`.
    pub value: Value,
}

impl ConfigEntitlement {
    /// A config value.
    pub fn new(value: impl Into<Value>) -> Self {
        ConfigEntitlement { value: value.into() }
    }
}

/// A whole-number limit or no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Limit {
    /// At most this many.
    Count(u64),
    /// No limit (`"unlimited"`).
    Unlimited,
}

impl From<u64> for Limit {
    fn from(count: u64) -> Self {
        Limit::Count(count)
    }
}

impl Serialize for Limit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Limit::Count(count) => serializer.serialize_u64(*count),
            Limit::Unlimited => serializer.serialize_str("unlimited"),
        }
    }
}

impl<'de> Deserialize<'de> for Limit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) if text == "unlimited" => Ok(Limit::Unlimited),
            Value::Number(number) => {
                number.as_u64().map(Limit::Count).ok_or_else(|| D::Error::custom("limit must be a whole number"))
            }
            other => Err(D::Error::custom(format!("limit must be a number or \"unlimited\", got {other}"))),
        }
    }
}

/// Value of a `capacity` feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CapacityEntitlement {
    /// Number of units, or unlimited.
    pub limit: Limit,
    /// Whether the limit is multiplied by the quantity bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<bool>,
}

impl CapacityEntitlement {
    /// A capacity with this limit.
    pub fn new(limit: impl Into<Limit>) -> Self {
        CapacityEntitlement { limit: limit.into(), per_unit: None }
    }

    /// Multiplies the limit by the quantity bought.
    pub fn per_unit(mut self, per_unit: bool) -> Self {
        self.per_unit = Some(per_unit);
        self
    }
}

/// Value of a `metered` feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeteredEntitlement {
    /// Allowance per period as a decimal string, or `"unlimited"`.
    pub limit: String,
    /// Period the allowance resets on.
    pub period: EntitlementPeriod,
    /// What happens past the limit.
    pub on_exceed: MeteredOnExceed,
    /// Price that bills the overage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overage_price_id: Option<String>,
    /// Usage thresholds that trigger a warning, as decimal strings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warn_at: Option<Vec<String>>,
    /// Whether the limit is multiplied by the quantity bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<bool>,
}

impl MeteredEntitlement {
    /// A metered allowance. `limit` is a decimal string or `"unlimited"`.
    pub fn new(limit: impl Into<String>, period: EntitlementPeriod, on_exceed: MeteredOnExceed) -> Self {
        MeteredEntitlement {
            limit: limit.into(),
            period,
            on_exceed,
            overage_price_id: None,
            warn_at: None,
            per_unit: None,
        }
    }

    /// Price that bills the overage.
    pub fn overage_price_id(mut self, price_id: impl Into<String>) -> Self {
        self.overage_price_id = Some(price_id.into());
        self
    }

    /// Usage thresholds that trigger a warning, as decimal strings.
    pub fn warn_at(mut self, thresholds: impl Into<Vec<String>>) -> Self {
        self.warn_at = Some(thresholds.into());
        self
    }

    /// Multiplies the limit by the quantity bought.
    pub fn per_unit(mut self, per_unit: bool) -> Self {
        self.per_unit = Some(per_unit);
        self
    }
}

/// Value of a `rate` feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RateEntitlement {
    /// Requests allowed per window.
    pub limit: u64,
    /// Window of the limit.
    pub window: RateWindow,
    /// Extra requests allowed in a burst.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burst: Option<u64>,
}

impl RateEntitlement {
    /// A rate limit.
    pub fn new(limit: u64, window: RateWindow) -> Self {
        RateEntitlement { limit, window, burst: None }
    }

    /// Extra requests allowed in a burst.
    pub fn burst(mut self, burst: u64) -> Self {
        self.burst = Some(burst);
        self
    }
}

/// Value of a `credit` feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreditEntitlement {
    /// Credits granted, as a decimal string.
    pub amount: String,
    /// Once or every period.
    pub grant: CreditGrant,
    /// Period of a `per_period` grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<EntitlementPeriod>,
    /// Whether unused credits carry over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollover: Option<CreditRollover>,
    /// Days after which granted credits expire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_after_days: Option<u32>,
    /// Whether the amount is multiplied by the quantity bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<bool>,
}

impl CreditEntitlement {
    /// A credit grant. `amount` is a decimal string.
    pub fn new(amount: impl Into<String>, grant: CreditGrant) -> Self {
        CreditEntitlement {
            amount: amount.into(),
            grant,
            period: None,
            rollover: None,
            expires_after_days: None,
            per_unit: None,
        }
    }

    /// Period of a `per_period` grant.
    pub fn period(mut self, period: EntitlementPeriod) -> Self {
        self.period = Some(period);
        self
    }

    /// Whether unused credits carry over.
    pub fn rollover(mut self, rollover: CreditRollover) -> Self {
        self.rollover = Some(rollover);
        self
    }

    /// Days after which granted credits expire.
    pub fn expires_after_days(mut self, days: u32) -> Self {
        self.expires_after_days = Some(days);
        self
    }

    /// Multiplies the amount by the quantity bought.
    pub fn per_unit(mut self, per_unit: bool) -> Self {
        self.per_unit = Some(per_unit);
        self
    }
}

/// Whether unused credits carry over to the next period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreditRollover {
    /// Whether credits carry over.
    pub enabled: bool,
    /// Most credits carried over, as a decimal string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
}

impl CreditRollover {
    /// Turns rollover on or off.
    pub fn new(enabled: bool) -> Self {
        CreditRollover { enabled, max: None }
    }

    /// Most credits carried over, as a decimal string.
    pub fn max(mut self, max: impl Into<String>) -> Self {
        self.max = Some(max.into());
        self
    }
}

params! {
    /// Parameters of `features().create(..)`.
    pub struct CreateFeature {
        required {
            /// Key unique per account: lowercase letters, digits, `_`, `.` or `-`.
            lookup_key: String,
            /// Display name.
            name: String,
            /// Kind of feature. Fixed after creation.
            r#type: FeatureType,
        }
        query {
            /// Owning account, sent as a query parameter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Description.
        description: String,
        /// Defaults to the first aggregation allowed for the type.
        aggregation: FeatureAggregation,
        /// Required for `config` features.
        config_kind: FeatureConfigKind,
        /// Values a `config` feature may take (texts, numbers or booleans).
        allowed_values: Vec<Value>,
        /// Required for `capacity` and `credit` features.
        unit_label: String,
        /// Required for `metered` and `credit` features: an active meter of the account. Fixed after creation.
        meter_id: String,
        /// Free-form metadata.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `features().update(..)`.
    pub struct UpdateFeature {
        query {
            /// Account of the feature, sent as a query parameter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Display name.
        name: String,
        /// Description; `None` clears it.
        description: Option<String>,
        /// How several sources merge.
        aggregation: FeatureAggregation,
        /// Free-form metadata.
        metadata: Metadata,
        /// Fixed: only the stored value is accepted.
        r#type: FeatureType,
        /// Fixed: only the stored value is accepted.
        meter_id: Option<String>,
    }
}

params! {
    /// The account of a call that addresses one feature by id.
    pub struct FeatureScope {
        /// Account of the feature. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Filters of `features().list(..)`.
    pub struct ListFeatures {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Only the feature with this lookup key.
        lookup_key: String,
        /// Only features of this type.
        r#type: FeatureType,
        /// Only features with this status. Archived features are listed only with `Archived`.
        status: FeatureStatus,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}
