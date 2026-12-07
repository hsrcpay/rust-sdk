//! Payment provider configs: the account's connections to payment providers, their fee rules and where routing
//! uses them.
//!
//! Configs are written in live mode only: a sandbox key (`sk_test_...`) can read them, but creating, changing or
//! deleting a config or a fee rule answers 403 (sandbox configs are provisioned by the platform).

use std::fmt;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::http::{Call, HttpClient, Request};
use crate::payment_providers::MethodKind;
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Connections to payment providers: `list`, `create`, `retrieve`, `update`, `delete`, `routing`, and their
    /// `fee_rules`.
    pub fn payment_provider_configs(&self) -> PaymentProviderConfigs<'_> {
        PaymentProviderConfigs { http: self.http() }
    }
}

/// The payment provider configs API. Get it with [`Client::payment_provider_configs`].
#[derive(Debug, Clone, Copy)]
pub struct PaymentProviderConfigs<'a> {
    http: &'a HttpClient,
}

impl<'a> PaymentProviderConfigs<'a> {
    /// Fee rules of a config: `list`, `create`, `update`, `delete` and `options`.
    pub fn fee_rules(&self) -> FeeRules<'a> {
        FeeRules { http: self.http }
    }

    /// Returns one page of the account's configs. Secret credentials are masked. `GET /v1/payment-provider-configs`
    pub fn list(&self, params: ListPaymentProviderConfigs) -> Call<Page<PaymentProviderConfig>> {
        Call::page(self.http, Request::get(&["v1", "payment-provider-configs"]).query(&params))
    }

    /// Connects the account to a provider after validating the credentials, options and capabilities against
    /// the provider definition. The API requires `account_id` here, even with a secret key.
    /// `POST /v1/payment-provider-configs`
    pub fn create(&self, account_id: &str, params: CreatePaymentProviderConfig) -> Call<PaymentProviderConfig> {
        let request = Request::post(&["v1", "payment-provider-configs"])
            .query_param("account_id", Some(account_id))
            .json(&params);
        Call::data(self.http, request)
    }

    /// Returns one config with its fee rules and `definition_issues`. `GET /v1/payment-provider-configs/{id}`
    pub fn retrieve(&self, config_id: &str) -> Call<PaymentProviderConfig> {
        Call::data(self.http, Request::get(&["v1", "payment-provider-configs", config_id]))
    }

    /// Changes a config. Fields left out keep their value; inside `credentials` and `options`, keys left out keep
    /// their stored value. Credentials, options and capabilities are validated again together.
    /// `PUT /v1/payment-provider-configs/{id}`
    pub fn update(&self, config_id: &str, params: UpdatePaymentProviderConfig) -> Call<PaymentProviderConfig> {
        let request = Request::put(&["v1", "payment-provider-configs", config_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Deletes a config; charges keep pointing to it. Returns `true` on success.
    /// `DELETE /v1/payment-provider-configs/{id}`
    pub fn delete(&self, config_id: &str) -> Call<bool> {
        Call::data(self.http, Request::delete(&["v1", "payment-provider-configs", config_id]))
    }

    /// Returns the rules of the active routing policy that use the config. `GET /v1/payment-provider-configs/{id}/routing`
    pub fn routing(&self, config_id: &str) -> Call<ConfigRouting> {
        self.routing_with(config_id, GetConfigRouting::new())
    }

    /// Returns the rules of the active routing policy of the given account that use the config.
    /// `GET /v1/payment-provider-configs/{id}/routing`
    pub fn routing_with(&self, config_id: &str, params: GetConfigRouting) -> Call<ConfigRouting> {
        let request = Request::get(&["v1", "payment-provider-configs", config_id, "routing"]).query(&params);
        Call::data(self.http, request)
    }
}

/// The fee rules API. Get it with [`PaymentProviderConfigs::fee_rules`].
///
/// A fee rule says what the provider charges for payments that match it: a percentage plus a fixed amount.
/// The match (method key, installments, card origin, currency) is unique per config.
#[derive(Debug, Clone, Copy)]
pub struct FeeRules<'a> {
    http: &'a HttpClient,
}

impl FeeRules<'_> {
    /// Returns every fee rule of a config, as a plain list, ordered by method key (any method first),
    /// installments, card origin and currency. `GET /v1/payment-provider-configs/{id}/fee-rules`
    pub fn list(&self, config_id: &str) -> Call<Vec<FeeRule>> {
        Call::data(self.http, Request::get(&["v1", "payment-provider-configs", config_id, "fee-rules"]))
    }

    /// Adds a fee rule. A match that another rule already has fails with 409 naming that rule.
    /// `POST /v1/payment-provider-configs/{id}/fee-rules`
    pub fn create(&self, config_id: &str, params: CreateFeeRule) -> Call<FeeRule> {
        let request = Request::post(&["v1", "payment-provider-configs", config_id, "fee-rules"]).json(&params);
        Call::data(self.http, request)
    }

    /// Changes a fee rule. Fields left out keep their value; `None` on a match field sets it to "any".
    /// `PUT /v1/payment-provider-configs/{id}/fee-rules/{rule_id}`
    pub fn update(&self, config_id: &str, rule_id: &str, params: UpdateFeeRule) -> Call<FeeRule> {
        let request = Request::put(&["v1", "payment-provider-configs", config_id, "fee-rules", rule_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Deletes a fee rule. Returns `true` on success.
    /// `DELETE /v1/payment-provider-configs/{id}/fee-rules/{rule_id}`
    pub fn delete(&self, config_id: &str, rule_id: &str) -> Call<bool> {
        Call::data(self.http, Request::delete(&["v1", "payment-provider-configs", config_id, "fee-rules", rule_id]))
    }

    /// Returns what a fee rule of this config can match: the allowed method keys with their installment counts,
    /// card origins, currencies and the percent range. `GET /v1/payment-provider-configs/{id}/fee-rules/options`
    pub fn options(&self, config_id: &str) -> Call<FeeRuleOptions> {
        Call::data(self.http, Request::get(&["v1", "payment-provider-configs", config_id, "fee-rules", "options"]))
    }
}

string_enum! {
    /// Whether a config takes payments.
    pub enum PaymentProviderConfigStatus {
        /// Routing can use the config.
        Active = "active",
        /// Routing skips the config.
        Disabled = "disabled",
    }
}

string_enum! {
    /// Where a card was issued, relative to the account.
    pub enum CardOrigin {
        /// Issued in the account's country.
        Domestic = "domestic",
        /// Issued abroad.
        International = "international",
    }
}

/// A connection of the account to a payment provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentProviderConfig {
    /// Config id.
    pub id: String,
    /// Account the config belongs to.
    pub account_id: String,
    /// Display name.
    pub name: String,
    /// Identifier of the provider in the catalog.
    pub provider_identifier: String,
    /// Whether the config takes payments.
    pub status: PaymentProviderConfigStatus,
    /// URL to paste into the provider's dashboard so it can send notifications. `None` when the provider sends
    /// none.
    #[serde(default)]
    pub webhook_url: Option<String>,
    /// The credentials, masked: a secret field comes back as `{ "secret": true, "set": bool, "hint": .. }`, the
    /// other fields as stored.
    #[serde(default)]
    pub credentials: Map<String, Value>,
    /// Non-secret provider settings.
    #[serde(default)]
    pub options: Map<String, Value>,
    /// The methods the merchant contract allows, a subset of the provider capabilities. Amounts in it are
    /// decimal strings.
    #[serde(default)]
    pub allowed_capabilities: Vec<Value>,
    /// Hash of the provider definition the config was last written against.
    pub definition_hash_at_write: String,
    /// What the current provider definition no longer accepts in this config. Empty when the config is valid.
    #[serde(default)]
    pub definition_issues: Vec<DefinitionIssue>,
    /// Your key-value data.
    #[serde(default)]
    pub metadata: Metadata,
    /// Whether the config is deleted.
    #[serde(default)]
    pub deleted: bool,
    /// When the config was created, ISO 8601.
    pub created_at: String,
    /// When the config last changed, ISO 8601.
    pub updated_at: String,
    /// The fee rules, without labels. Present on `retrieve`.
    #[serde(default)]
    pub fee_rules: Option<Vec<FeeRule>>,
}

/// Something in a config that the current provider definition no longer accepts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DefinitionIssue {
    /// Path of the field, for example `credentials.api_key`.
    pub path: String,
    /// Machine-readable reason.
    pub code: String,
    /// Human-readable reason.
    pub message: String,
}

/// What a provider charges for the payments a rule matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeeRule {
    /// Fee rule id.
    pub id: String,
    /// Config the rule belongs to.
    pub payment_provider_config_id: String,
    /// Method key the rule matches. `None` matches any method.
    #[serde(default)]
    pub method_key: Option<String>,
    /// Installment count the rule matches. `None` is a single payment.
    #[serde(default)]
    pub installments: Option<u32>,
    /// Card origin the rule matches. `None` matches any origin.
    #[serde(default)]
    pub card_origin: Option<CardOrigin>,
    /// Payment currency the rule matches. `None` matches any currency.
    #[serde(default)]
    pub currency: Option<Currency>,
    /// Percentage fee in basis points (290 is 2.90%).
    pub percent_bps: u32,
    /// Fixed fee in minor units of `fixed_currency`.
    #[serde(deserialize_with = "minor_units", serialize_with = "minor_units_as_string")]
    pub fixed_minor: i64,
    /// Currency of the fixed fee.
    pub fixed_currency: Currency,
    /// Readable method name; "Any method" when `method_key` is `None`. Set by the fee rule routes.
    #[serde(default)]
    pub method_label: Option<String>,
    /// Kind of the matched method. Set by the fee rule routes.
    #[serde(default)]
    pub method_kind: Option<MethodKind>,
    /// "Single payment" or "N installments". Set by the fee rule routes.
    #[serde(default)]
    pub installments_label: Option<String>,
    /// `percent_bps` as a decimal string, for example `2.90`. Set by the fee rule routes.
    #[serde(default)]
    pub percent: Option<String>,
    /// When the rule was created, ISO 8601.
    pub created_at: String,
    /// When the rule last changed, ISO 8601.
    pub updated_at: String,
}

/// What a fee rule of a config can match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeeRuleOptions {
    /// Methods the config allows.
    #[serde(default)]
    pub methods: Vec<FeeRuleMethodOption>,
    /// Whether any allowed method offers installments.
    #[serde(default)]
    pub supports_installments: bool,
    /// Card origins a rule can match.
    #[serde(default)]
    pub card_origins: Vec<CardOrigin>,
    /// Currencies a rule can match.
    #[serde(default)]
    pub currencies: Vec<Currency>,
    /// Allowed range of `percent_bps`.
    pub percent_bps: PercentBpsRange,
}

/// One method a fee rule can match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeeRuleMethodOption {
    /// Method key, for example `card:visa`.
    pub method_key: String,
    /// Readable name.
    pub label: String,
    /// Kind of the method.
    pub kind: MethodKind,
    /// Whether the method offers installments.
    #[serde(default)]
    pub supports_installments: bool,
    /// Installment counts the method offers.
    #[serde(default)]
    pub installment_counts: Vec<u32>,
    /// Whether `card_origin` applies to the method.
    #[serde(default)]
    pub card_origin_applicable: bool,
}

/// Allowed range of a percentage in basis points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PercentBpsRange {
    /// Smallest value.
    pub min: u32,
    /// Largest value.
    pub max: u32,
}

/// The rules of the active routing policy that use a config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConfigRouting {
    /// The config.
    pub config_id: String,
    /// The active routing policy. `None` when the account has none.
    #[serde(default)]
    pub policy: Option<RoutingPolicyVersion>,
    /// Whether any rule of the active policy lists the config.
    #[serde(default)]
    pub referenced: bool,
    /// The rules that list the config.
    #[serde(default)]
    pub references: Vec<RoutingReference>,
}

/// A version of a routing policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RoutingPolicyVersion {
    /// Policy id.
    pub id: String,
    /// Policy version.
    pub version: i64,
}

/// A routing rule that lists a config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RoutingReference {
    /// Policy id.
    pub policy_id: String,
    /// Policy version.
    pub policy_version: i64,
    /// Rule id.
    pub rule_id: String,
    /// Priority of the rule in the policy.
    pub priority: i64,
    /// 1-based position of the config in the rule's config list.
    pub position: i64,
    /// How the rule picks among its configs: `ordered`, `cheapest` or `weighted`.
    pub strategy: String,
}

/// Credentials of a provider connection: a JSON object whose keys the provider defines (see
/// `credentials_fields` of the catalog entry). Its `Debug` output shows the keys, never the values.
#[derive(Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ProviderCredentials(Map<String, Value>);

impl ProviderCredentials {
    /// Starts with no field.
    pub fn new() -> Self {
        Self(Map::new())
    }

    /// Adds one field.
    pub fn insert(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.0.insert(key.into(), value.into());
        self
    }

    /// The fields.
    pub fn as_map(&self) -> &Map<String, Value> {
        &self.0
    }
}

impl Default for ProviderCredentials {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Map<String, Value>> for ProviderCredentials {
    fn from(fields: Map<String, Value>) -> Self {
        Self(fields)
    }
}

impl fmt::Debug for ProviderCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut map = f.debug_map();
        for key in self.0.keys() {
            map.entry(key, &"***");
        }
        map.finish()
    }
}

params! {
    /// Filters of `payment_provider_configs().list(..)`.
    pub struct ListPaymentProviderConfigs {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `payment_provider_configs().create(..)`.
    pub struct CreatePaymentProviderConfig {
        required {
            /// Identifier of a provider in the catalog (`payment_providers().list(..)`).
            provider_identifier: String,
            /// Secrets of the provider, validated against its credentials schema.
            credentials: ProviderCredentials,
            /// The methods the merchant contract allows, a subset of the provider `capabilities`. There is no
            /// wildcard: to allow everything, send the provider's full list. `suggested_allowed_capabilities` of
            /// the catalog entry is a good start.
            allowed_capabilities: Vec<Value>,
        }
        /// Display name. Defaults to "unnamed provider config".
        name: String,
        /// Whether the config takes payments.
        status: PaymentProviderConfigStatus,
        /// Non-secret provider settings, validated against its options schema.
        options: Map<String, Value>,
        /// Your key-value data.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `payment_provider_configs().update(..)`. Fields left unset keep their value.
    pub struct UpdatePaymentProviderConfig {
        /// Display name.
        name: String,
        /// Whether the config takes payments.
        status: PaymentProviderConfigStatus,
        /// Credential fields to change; fields left out keep their stored value. A masked value is refused.
        credentials: ProviderCredentials,
        /// Option fields to change; fields left out keep their stored value.
        options: Map<String, Value>,
        /// The new list of allowed methods.
        allowed_capabilities: Vec<Value>,
        /// Your key-value data.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `payment_provider_configs().routing_with(..)`.
    pub struct GetConfigRouting {
        /// Account whose routing policy is read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `payment_provider_configs().fee_rules().create(..)`. Match fields left unset match anything.
    pub struct CreateFeeRule {
        required {
            /// Percentage fee in basis points, 0 to 10000 (290 is 2.90%).
            percent_bps: u32,
            /// Fixed fee in minor units of `fixed_currency`.
            fixed_minor: i64,
            /// Currency of the fixed fee.
            fixed_currency: Currency,
        }
        /// A method key the config allows (see `fee_rules().options(..)`).
        method_key: String,
        /// Installment count, 2 or more, for a method that offers it. Unset is a single payment.
        installments: u32,
        /// Card origin. Card methods only.
        card_origin: CardOrigin,
        /// Payment currency.
        currency: Currency,
    }
}

params! {
    /// Parameters of `payment_provider_configs().fee_rules().update(..)`. Fields left unset keep their value.
    pub struct UpdateFeeRule {
        /// Method key; `None` matches any method.
        method_key: Option<String>,
        /// Installment count; `None` is a single payment.
        installments: Option<u32>,
        /// Card origin; `None` matches any origin.
        card_origin: Option<CardOrigin>,
        /// Payment currency; `None` matches any currency.
        currency: Option<Currency>,
        /// Percentage fee in basis points, 0 to 10000.
        percent_bps: u32,
        /// Fixed fee in minor units of `fixed_currency`.
        fixed_minor: i64,
        /// Currency of the fixed fee.
        fixed_currency: Currency,
    }
}

/// Reads minor units sent as a decimal string (or as a number).
fn minor_units<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Number(i64),
        Text(String),
    }
    match Raw::deserialize(deserializer)? {
        Raw::Number(number) => Ok(number),
        Raw::Text(text) => text.trim().parse().map_err(de::Error::custom),
    }
}

/// Writes minor units back the way the API sends them: as a decimal string.
fn minor_units_as_string<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
