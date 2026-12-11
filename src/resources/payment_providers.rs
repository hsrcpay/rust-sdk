//! Payment providers: the read-only catalog of the providers an account can connect to.
//!
//! Each entry describes the credentials and options a connection needs, the methods the provider supports
//! (`method_kinds`, `method_keys` and `capabilities`) and the capabilities a new connection should start with.
//! Connect a provider with `payment_provider_configs().create(..)`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
pub use crate::payment_methods::MethodKind;
use crate::{Client, Page};

impl Client {
    /// The provider catalog: `list` and `retrieve`.
    pub fn payment_providers(&self) -> PaymentProviders<'_> {
        PaymentProviders { http: self.http() }
    }
}

/// The payment providers API. Get it with [`Client::payment_providers`].
#[derive(Debug, Clone, Copy)]
pub struct PaymentProviders<'a> {
    http: &'a HttpClient,
}

impl PaymentProviders<'_> {
    /// Returns one page of the catalog, ordered by name. `GET /v1/payment-providers`
    pub fn list(&self, params: ListPaymentProviders) -> Call<Page<PaymentProvider>> {
        let request = Request::get(&["v1", "payment-providers"])
            .query(&params)
            .query_param("sandbox_mode", sandbox_mode(params.sandbox_mode));
        Call::page(self.http, request)
    }

    /// Returns one provider by its identifier, for example `stripe`. `GET /v1/payment-providers/{id}`
    pub fn retrieve(&self, identifier: &str) -> Call<PaymentProvider> {
        self.retrieve_with(identifier, RetrievePaymentProvider::new())
    }

    /// Returns one provider by its identifier, in the given mode. `GET /v1/payment-providers/{id}`
    pub fn retrieve_with(&self, identifier: &str, params: RetrievePaymentProvider) -> Call<PaymentProvider> {
        let request = Request::get(&["v1", "payment-providers", identifier])
            .query(&params)
            .query_param("sandbox_mode", sandbox_mode(params.sandbox_mode));
        Call::data(self.http, request)
    }
}

/// `sandbox_mode` is sent as the strings `true` and `false`: `false` means production, so it is not dropped.
fn sandbox_mode(value: Option<bool>) -> Option<&'static str> {
    value.map(|sandbox| if sandbox { "true" } else { "false" })
}

string_enum! {
    /// Environment a provider runs in.
    pub enum ProviderEnvironment {
        /// Live payments.
        Production = "production",
        /// Test payments.
        Sandbox = "sandbox",
    }
}

/// Where a provider operates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum ProviderCountries {
    /// ISO 3166-1 alpha-2 codes of the countries served.
    Countries(Vec<String>),
    /// A scope name. The API sends `"global"` for providers that serve every country.
    Scope(String),
}

impl ProviderCountries {
    /// Whether the provider serves every country.
    pub fn is_global(&self) -> bool {
        matches!(self, ProviderCountries::Scope(scope) if scope == "global")
    }
}

/// A provider of the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentProvider {
    /// Stable identifier, for example `stripe`. Use it as `provider_identifier` of a config.
    pub identifier: String,
    /// Display name.
    pub name: String,
    /// Provider family; several identifiers can share one.
    pub family: String,
    /// Where the provider operates.
    pub countries: ProviderCountries,
    /// Environments the provider runs in.
    #[serde(default)]
    pub environments: Vec<ProviderEnvironment>,
    /// Hash of the provider definition. Configs record the hash they were written against.
    pub definition_hash: String,
    /// Credential fields a config needs.
    #[serde(default)]
    pub credentials_fields: Vec<ProviderField>,
    /// Option fields a config can set.
    #[serde(default)]
    pub options_fields: Vec<ProviderField>,
    /// JSON Schema of the credentials.
    #[serde(default)]
    pub credentials_schema: Option<Value>,
    /// JSON Schema of the options.
    #[serde(default)]
    pub options_schema: Option<Value>,
    /// How the provider sends notifications back.
    #[serde(default)]
    pub ingest: Value,
    /// Method kinds the provider supports.
    #[serde(default)]
    pub method_kinds: Vec<MethodKind>,
    /// Method keys the provider supports, for example `card:visa` or `wallet:cash_app_pay`.
    #[serde(default)]
    pub method_keys: Vec<String>,
    /// Everything the provider can do, per method. Amounts in it are decimal strings.
    #[serde(default)]
    pub capabilities: Vec<Value>,
    /// What a new config should start with: every method, with only the card flows the provider gives to every
    /// merchant. Same shape as `capabilities`.
    #[serde(default)]
    pub suggested_allowed_capabilities: Vec<Value>,
}

/// One credentials or options field of a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProviderField {
    /// Key of the field in `credentials` or `options`.
    pub key: String,
    /// Display name.
    pub label: String,
    /// Whether the value is a secret. Secret values are never returned.
    #[serde(default)]
    pub secret: bool,
    /// Whether the field must be given.
    #[serde(default)]
    pub required: bool,
    /// Help text for the field.
    #[serde(default)]
    pub help_text: Option<String>,
    /// Example value.
    #[serde(default)]
    pub placeholder: Option<String>,
    /// Display order.
    #[serde(default)]
    pub order: Option<f64>,
}

params! {
    /// Filters of `payment_providers().list(..)`.
    pub struct ListPaymentProviders {
        query {
            /// `true` lists sandbox providers only, `false` production only. Not together with `account_id`.
            sandbox_mode: bool,
        }
        /// Lists the providers of this account's mode (a test account is sandbox). Not together with
        /// `sandbox_mode`. With neither, every environment is listed.
        account_id: String,
        /// Matches identifier, name, family and method keys.
        query: String,
        /// Only providers that support this method kind.
        method_kind: MethodKind,
        /// Only providers that support this method key, for example `card:visa`.
        method_key: String,
        /// Only providers that serve this country or every country.
        country: String,
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
    }
}

params! {
    /// Mode of `payment_providers().retrieve_with(..)`.
    pub struct RetrievePaymentProvider {
        query {
            /// `true` for the sandbox definition, `false` for production. Not together with `account_id`.
            sandbox_mode: bool,
        }
        /// Reads the provider in this account's mode (a test account is sandbox). Not together with
        /// `sandbox_mode`.
        account_id: String,
    }
}
