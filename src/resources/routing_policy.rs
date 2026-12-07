//! Routing policy: the account's rules that order provider configs, with their version history and a
//! simulator.
//!
//! Without an active policy the account runs on autopilot (cost order). A payment that pins configs with
//! `preferences.configIds` skips the policy.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::payment_methods::MethodKind;
pub use crate::payment_methods::{CardFunding, CardNetwork};
use crate::payments::{CaptureMethod, CardAuthentication, Channel, Reuse};
use crate::routing_plans::ExecutionStep;
use crate::{Client, Currency, Page};

impl Client {
    /// Routing policy: `retrieve`, `save`, `disable`, `simulate` and `versions()`.
    pub fn routing_policy(&self) -> RoutingPolicy<'_> {
        RoutingPolicy { http: self.http() }
    }
}

/// The routing policy API. Get it with [`Client::routing_policy`].
#[derive(Debug, Clone, Copy)]
pub struct RoutingPolicy<'a> {
    http: &'a HttpClient,
}

/// The version history of the routing policy. Get it with [`RoutingPolicy::versions`].
#[derive(Debug, Clone, Copy)]
pub struct RoutingPolicyVersions<'a> {
    http: &'a HttpClient,
}

impl<'a> RoutingPolicy<'a> {
    /// Returns the active policy, or `None` when the account runs on autopilot. `GET /v1/routing-policy`
    pub fn retrieve(&self) -> Call<Option<Policy>> {
        self.retrieve_with(RetrievePolicy::new())
    }

    /// Returns the active policy of the account in `params`, or `None`. `GET /v1/routing-policy`
    pub fn retrieve_with(&self, params: RetrievePolicy) -> Call<Option<Policy>> {
        Call::data(self.http, Request::get(&["v1", "routing-policy"]).query(&params))
    }

    /// Saves the full rule list as a new version and activates it; the previous version is archived.
    /// `PUT /v1/routing-policy`
    ///
    /// Errors in the rules answer `422` with the paths in `details.errors`; warnings are saved and returned.
    ///
    /// Every call writes a new version, so the SDK sends this request once and never repeats it on its own.
    pub fn save(&self, params: SavePolicy) -> Call<SavedPolicy> {
        Call::data(
            self.http,
            Request::put(&["v1", "routing-policy"])
                .query_param("account_id", params.account_id.as_deref())
                .json(&params)
                .send_once(),
        )
    }

    /// Archives the active policy: payments go back to autopilot. `DELETE /v1/routing-policy`
    pub fn disable(&self) -> Call<DisabledPolicy> {
        self.disable_with(DisablePolicy::new())
    }

    /// Archives the active policy of the account in `params`. `DELETE /v1/routing-policy`
    pub fn disable_with(&self, params: DisablePolicy) -> Call<DisabledPolicy> {
        Call::data(self.http, Request::delete(&["v1", "routing-policy"]).query(&params))
    }

    /// Runs the real resolver on a sample payment and returns the ordered steps and the rejected configs.
    /// Writes nothing. `POST /v1/routing-policy/simulate`
    ///
    /// Without `rules` the active policy runs.
    pub fn simulate(&self, params: SimulateRouting) -> Call<Simulation> {
        Call::data(
            self.http,
            Request::post(&["v1", "routing-policy", "simulate"])
                .query_param("account_id", params.account_id.as_deref())
                .json(&params),
        )
    }

    /// The version history: `list` and `retrieve`.
    pub fn versions(&self) -> RoutingPolicyVersions<'a> {
        RoutingPolicyVersions { http: self.http }
    }
}

impl RoutingPolicyVersions<'_> {
    /// Returns one page of policy versions, newest first. `GET /v1/routing-policy/versions`
    pub fn list(&self, params: ListPolicyVersions) -> Call<Page<PolicyVersion>> {
        Call::page(self.http, Request::get(&["v1", "routing-policy", "versions"]).query(&params))
    }

    /// Returns one policy version with its rules. `GET /v1/routing-policy/versions/{id}`
    pub fn retrieve(&self, version_id: &str) -> Call<Policy> {
        self.retrieve_with(version_id, RetrievePolicy::new())
    }

    /// Returns one policy version of the account in `params`. `GET /v1/routing-policy/versions/{id}`
    pub fn retrieve_with(&self, version_id: &str, params: RetrievePolicy) -> Call<Policy> {
        Call::data(self.http, Request::get(&["v1", "routing-policy", "versions", version_id]).query(&params))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------------------------------------------

string_enum! {
    /// Status of a policy version.
    pub enum PolicyStatus {
        /// The version in use.
        Active = "active",
        /// A replaced or disabled version.
        Archived = "archived",
    }
}

string_enum! {
    /// How a rule orders its configs.
    pub enum RoutingStrategy {
        /// In the listed order.
        Ordered = "ordered",
        /// Cheapest first.
        Cheapest = "cheapest",
        /// Randomly by `weights`.
        Weighted = "weighted",
    }
}

string_enum! {
    /// Which policy a simulation ran.
    pub enum PolicySource {
        /// The `rules` of the request.
        Candidate = "candidate",
        /// The active policy.
        Active = "active",
        /// No policy (autopilot).
        None = "none",
    }
}

string_enum! {
    /// What decided the order in a simulation.
    pub enum SimulatedOrigin {
        /// No policy or no matching rule: cost order.
        Autopilot = "autopilot",
        /// A policy rule.
        Policy = "policy",
        /// Pinned configs.
        Pinned = "pinned",
    }
}

string_enum! {
    /// 3D Secure enrollment of a sample card.
    pub enum ThreeDsEnrollment {
        /// Enrolled.
        Enrolled = "enrolled",
        /// Not enrolled.
        NotEnrolled = "not_enrolled",
        /// Not known (the default).
        Undetermined = "unknown",
    }
}

string_enum! {
    /// Where a sample card's token comes from.
    pub enum CardTokenSource {
        /// A plain card (the default).
        None = "none",
        /// Apple Pay.
        ApplePay = "apple_pay",
        /// Google Pay.
        GooglePay = "google_pay",
    }
}

string_enum! {
    /// Why a config was left out of a plan.
    pub enum RejectReason {
        /// The provider is disabled.
        ProviderDisabled = "provider_disabled",
        /// The provider is in maintenance.
        ProviderMaintenance = "provider_maintenance",
        /// The method is restricted.
        MethodRestricted = "method_restricted",
        /// The method is not available in the account's country.
        MethodNotAvailableInAccountCountry = "method_not_available_in_account_country",
        /// The provider is not available in the account's country.
        ProviderNotAvailableInAccountCountry = "provider_not_available_in_account_country",
        /// The config is disabled.
        ConfigDisabled = "config_disabled",
        /// The config does not match the provider definition.
        ConfigInvalidAgainstDefinition = "config_invalid_against_definition",
        /// The method kind was not requested.
        MethodKindNotRequested = "method_kind_not_requested",
        /// The provider does not support the method.
        MethodNotSupported = "method_not_supported",
        /// The config does not allow the method.
        MethodNotAllowed = "method_not_allowed",
        /// No network of the card is accepted.
        NoAcceptanceNetwork = "no_acceptance_network",
        /// The currency is not supported.
        CurrencyNotSupported = "currency_not_supported",
        /// The customer country is not supported.
        CustomerCountryNotSupported = "customer_country_not_supported",
        /// The amount is out of range.
        AmountOutOfRange = "amount_out_of_range",
        /// The capture mode is not supported.
        CaptureModeNotSupported = "capture_mode_not_supported",
        /// The POS has no 3D Secure.
        PosNoThreeDs = "pos_no_three_ds",
        /// The POS has no non-3D Secure.
        PosNoNonThreeDs = "pos_no_non_three_ds",
        /// The contract has no 3D Secure.
        ContractNoThreeDs = "contract_no_three_ds",
        /// The contract has no non-3D Secure.
        ContractNoNonThreeDs = "contract_no_non_three_ds",
        /// The card is not enrolled in 3D Secure.
        CardNotEnrolled = "card_not_enrolled",
        /// The issuer requires 3D Secure.
        IssuerRequiresThreeDs = "issuer_requires_three_ds",
        /// The request requires 3D Secure.
        RequestRequiresThreeDs = "request_requires_three_ds",
        /// The contract allows hosted flows only.
        ContractHostedFlowsOnly = "contract_hosted_flows_only",
        /// The POS has no hosted flow.
        PosNoHostedFlow = "pos_no_hosted_flow",
        /// The contract has no hosted flow.
        ContractNoHostedFlow = "contract_no_hosted_flow",
        /// Installments are not supported.
        InstallmentsNotSupported = "installments_not_supported",
        /// Installments need a domestic card.
        InstallmentsRequiresDomesticCard = "installments_requires_domestic_card",
        /// Reuse is not supported.
        ReuseNotSupported = "reuse_not_supported",
        /// No provider token for the saved method.
        NoProviderToken = "no_provider_token",
        /// A pinned config was not found.
        PinnedConfigNotFound = "pinned_config_not_found",
        /// Other configs were pinned.
        NotPinned = "not_pinned",
        /// A retry needs a customer.
        RetryRequiresCustomer = "retry_requires_customer",
        /// The plan already has the most candidates allowed.
        MaxCandidatesExceeded = "max_candidates_exceeded",
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Responses
// ---------------------------------------------------------------------------------------------------------------

/// A version of the routing policy with its rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Policy {
    /// Policy version id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Version number.
    pub version: u32,
    /// Status of the version.
    pub status: PolicyStatus,
    /// Flow editor state, returned as it was sent.
    #[serde(default)]
    pub layout: Option<Value>,
    /// Who saved the version.
    #[serde(default)]
    pub created_by: Option<String>,
    /// When the version was saved, ISO 8601.
    pub created_at: String,
    /// Rules in priority order.
    #[serde(default)]
    pub rules: Vec<PolicyRule>,
}

/// One rule of a saved policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PolicyRule {
    /// Rule id.
    pub id: String,
    /// 1 based position in the list; lower runs first.
    pub priority: u32,
    /// Conditions; empty matches every payment.
    #[serde(default)]
    pub when: RuleConditions,
    /// The configs and how to order them.
    pub then: RuleTarget,
}

/// One entry of the version history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PolicyVersion {
    /// Policy version id.
    pub id: String,
    /// Version number.
    pub version: u32,
    /// Status of the version.
    pub status: PolicyStatus,
    /// Who saved the version.
    #[serde(default)]
    pub created_by: Option<String>,
    /// When the version was saved, ISO 8601.
    pub created_at: String,
    /// Number of rules.
    pub rule_count: u32,
}

/// The result of `routing_policy().save(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SavedPolicy {
    /// The new active version.
    pub policy: Policy,
    /// Findings that did not block the save.
    #[serde(default)]
    pub warnings: Vec<PolicyIssue>,
}

/// A validation finding of a rule list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PolicyIssue {
    /// Path into the request body, for example `rules[2].then.configIds[0]`.
    pub path: String,
    /// Machine-readable code.
    pub code: String,
    /// Message.
    pub message: String,
}

/// The result of `routing_policy().disable(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DisabledPolicy {
    /// Whether a policy was archived.
    pub disabled: bool,
    /// The archived version.
    #[serde(default)]
    pub policy_id: Option<String>,
    /// Number of the archived version.
    #[serde(default)]
    pub version: Option<u32>,
}

/// The result of `routing_policy().simulate(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Simulation {
    /// Which policy ran.
    pub policy_source: PolicySource,
    /// What decided the order.
    pub routing_origin: SimulatedOrigin,
    /// The execution steps in run order.
    #[serde(default)]
    pub steps: Vec<ExecutionStep>,
    /// Configs left out, with the reason.
    #[serde(default)]
    pub rejected: Vec<RejectedConfig>,
    /// Warnings of the candidate rules.
    #[serde(default)]
    pub warnings: Vec<PolicyIssue>,
}

/// A config left out of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RejectedConfig {
    /// Provider config id.
    #[serde(rename = "configId")]
    pub config_id: String,
    /// Why it was left out.
    pub reason: RejectReason,
}

// ---------------------------------------------------------------------------------------------------------------
// Rules (sent and read back)
// ---------------------------------------------------------------------------------------------------------------

params! {
    /// A rule to save: `when` the payment matches, use `then`.
    pub struct RoutingRule {
        required {
            /// The configs and how to order them.
            then: RuleTarget,
        }
        /// Conditions; unset matches every payment.
        when: RuleConditions,
    }
}

impl From<PolicyRule> for RoutingRule {
    fn from(rule: PolicyRule) -> Self {
        RoutingRule::new(rule.then).when(rule.when)
    }
}

params! {
    /// Conditions of a rule. A payment matches when every set condition holds.
    #[derive(::serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct RuleConditions {
        /// Method kinds.
        method_kinds: Vec<MethodKind>,
        /// Method keys, for example `card:visa`.
        method_keys: Vec<String>,
        /// Currencies.
        currencies: Vec<Currency>,
        /// Amount range in minor units.
        amount_minor: AmountRange,
        /// Card networks.
        card_networks: Vec<CardNetwork>,
        /// Card issuer countries (ISO 3166-1 alpha-2).
        card_countries: Vec<String>,
        /// Card issuers.
        issuers: Vec<String>,
        /// Inclusive ranges of BIN prefixes.
        bin_ranges: Vec<BinRange>,
        /// Installment count range; a single payment counts as 1.
        installments: InstallmentRange,
        /// Metadata values the payment must have.
        metadata: BTreeMap<String, String>,
    }
}

params! {
    /// What a rule does: the configs and how to order them.
    #[derive(::serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct RuleTarget {
        required {
            /// Provider config ids.
            config_ids: Vec<String>,
            /// How to order them.
            strategy: RoutingStrategy,
        }
        /// `weighted` only: weight per config id. A missing weight is 1; weight 0 places the config after the
        /// weighted ones.
        weights: BTreeMap<String, f64>,
    }
}

params! {
    /// An inclusive range of BIN prefixes (digit strings).
    #[derive(::serde::Deserialize)]
    pub struct BinRange {
        required {
            /// First prefix.
            from: String,
            /// Last prefix.
            to: String,
        }
    }
}

params! {
    /// An installment count range.
    #[derive(::serde::Deserialize)]
    pub struct InstallmentRange {
        /// Smallest count.
        min: u32,
        /// Largest count.
        max: u32,
    }
}

/// An amount range in minor units. The API sends the bounds as decimal strings; both forms are read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AmountRange {
    /// Smallest amount.
    #[serde(default, deserialize_with = "minor_amount", skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    /// Largest amount.
    #[serde(default, deserialize_with = "minor_amount", skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

impl AmountRange {
    /// Starts with no bound.
    pub fn new() -> Self {
        Self::default()
    }

    /// Smallest amount.
    pub fn min(mut self, value: i64) -> Self {
        self.min = Some(value);
        self
    }

    /// Largest amount.
    pub fn max(mut self, value: i64) -> Self {
        self.max = Some(value);
        self
    }
}

/// Reads an amount sent as a number or as a decimal string.
fn minor_amount<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Number(i64),
        Text(String),
    }
    match Option::<Raw>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Raw::Number(number)) => Ok(Some(number)),
        Some(Raw::Text(text)) => text
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| serde::de::Error::custom(format!("`{text}` is not an amount in minor units"))),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------------------------------------------

params! {
    /// Options of `routing_policy().retrieve_with(..)` and `versions().retrieve_with(..)`.
    pub struct RetrievePolicy {
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Options of `routing_policy().disable_with(..)`.
    pub struct DisablePolicy {
        /// Account to change. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `routing_policy().save(..)`.
    pub struct SavePolicy {
        required {
            /// The full rule list in priority order.
            rules: Vec<RoutingRule>,
        }
        query {
            /// Account to change. Defaults to the account of the API key.
            account_id: String,
        }
        /// Flow editor positions, stored as sent (at most 256 KB).
        layout: Value,
    }
}

params! {
    /// Filters of `routing_policy().versions().list(..)`.
    pub struct ListPolicyVersions {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `routing_policy().simulate(..)`.
    pub struct SimulateRouting {
        required {
            /// The sample payment.
            sample: SimulationSample,
        }
        query {
            /// Account to simulate for. Defaults to the account of the API key.
            account_id: String,
        }
        /// Candidate rules, as for a save. Unset runs the active policy.
        rules: Vec<RoutingRule>,
    }
}

params! {
    /// A sample payment for a simulation.
    pub struct SimulationSample {
        required {
            /// Amount in minor units.
            amount_minor: i64,
            /// Currency.
            currency: Currency,
            /// The payment method.
            method: SampleMethod,
        }
        /// Customer country (ISO 3166-1 alpha-2).
        customer_country: String,
        /// Number of installments.
        installments: u32,
        /// What the payment asks for.
        preferences: SamplePreferences,
        /// Metadata, matched by rule conditions.
        metadata: BTreeMap<String, String>,
        /// Seed of the `weighted` strategy, so a simulation is reproducible.
        seed: u32,
    }
}

/// The payment method of a sample payment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SampleMethod {
    /// A card.
    Card(SampleCard),
    /// A crypto asset.
    Crypto {
        /// Asset code, for example `usdc`.
        asset: String,
        /// Network, for example `solana`.
        network: String,
    },
    /// A wallet.
    Wallet {
        /// Method key, for example `wallet:cash_app_pay`.
        method_key: String,
    },
    /// A bank debit.
    BankDebit {
        /// Method key.
        method_key: String,
    },
    /// A bank transfer.
    BankTransfer {
        /// Method key.
        method_key: String,
    },
}

params! {
    /// Facts of a sample card.
    pub struct SampleCard {
        required {
            /// Card network.
            brand: CardNetwork,
        }
        /// Other networks that can process the card (co-badge).
        acceptance_networks: Vec<CardNetwork>,
        /// Funding (default `credit`).
        funding: CardFunding,
        /// Issuer country (ISO 3166-1 alpha-2).
        country: String,
        /// Issuer.
        issuer: String,
        /// BIN, up to 19 digits.
        bin: String,
        /// 3D Secure enrollment (default `unknown`).
        three_ds: ThreeDsEnrollment,
        /// Whether the issuer requires 3D Secure.
        issuer_requires_three_ds: bool,
        /// Where the token comes from (default `none`).
        token_source: CardTokenSource,
        /// Whether the platform holds the card data.
        platform_holds_card_data: bool,
    }
}

params! {
    /// Preferences of a sample payment.
    pub struct SamplePreferences {
        /// Allowed method kinds.
        method_kinds: Vec<MethodKind>,
        /// Capture (default `automatic`).
        capture: CaptureMethod,
        /// Card authentication (default `automatic`).
        card_authentication: CardAuthentication,
        /// Who initiates a payment with a saved method.
        reuse: Reuse,
        /// Where the customer pays.
        channel: Channel,
        /// Pinned provider configs.
        config_ids: Vec<String>,
    }
}
