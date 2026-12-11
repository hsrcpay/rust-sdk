//! The account: its profile, its settings and its activity feed.
//!
//! These routes take the account id in the path. With a secret key it is the id of the key's own account
//! (`ac_live_...` or `ac_test_...`); the API answers 403 for any other account.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Currency, Metadata};

impl Client {
    /// The account: `retrieve`, `update`, `delete` (sandbox only), its `settings` and its `activity`.
    pub fn account(&self) -> Accounts<'_> {
        Accounts { http: self.http() }
    }
}

/// The account API. Get it with [`Client::account`].
#[derive(Debug, Clone, Copy)]
pub struct Accounts<'a> {
    http: &'a HttpClient,
}

impl<'a> Accounts<'a> {
    /// Settings of the account: `retrieve`, `update` and `audit`.
    pub fn settings(&self) -> Settings<'a> {
        Settings { http: self.http }
    }

    /// Activity feed of the account: `list` and `retrieve`.
    pub fn activity(&self) -> Activity<'a> {
        Activity { http: self.http }
    }

    /// Returns the account. `GET /v1/accounts/{id}`
    pub fn retrieve(&self, account_id: &str) -> Call<Account> {
        Call::data(self.http, Request::get(&["v1", "accounts", account_id]))
    }

    /// Changes the profile of the account. Fields left out keep their value; metadata keys you send overwrite
    /// the stored ones and the other keys stay. `PUT /v1/accounts/{id}`
    pub fn update(&self, account_id: &str, params: UpdateAccount) -> Call<Account> {
        let request = Request::put(&["v1", "accounts", account_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Deletes a sandbox account. Only a sandbox key (`sk_test_...`) can do it; with a live key the API answers
    /// 403, because live accounts cannot be deleted. `DELETE /v1/accounts/{id}`
    pub fn delete(&self, account_id: &str) -> Call<DeleteAccountResult> {
        Call::data(self.http, Request::delete(&["v1", "accounts", account_id]))
    }
}

/// Result of `account().delete(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeleteAccountResult {
    /// Whether the account was deleted.
    pub success: bool,
}

/// The account settings API. Get it with [`Accounts::settings`].
#[derive(Debug, Clone, Copy)]
pub struct Settings<'a> {
    http: &'a HttpClient,
}

impl Settings<'_> {
    /// Returns every setting with its effective value, default and constraints for the mode of the key (live or
    /// sandbox). `GET /v1/accounts/{id}/settings`
    pub fn retrieve(&self, account_id: &str) -> Call<AccountSettings> {
        Call::data(self.http, Request::get(&["v1", "accounts", account_id, "settings"]))
    }

    /// Changes settings, all or nothing, and returns every setting.
    ///
    /// A secret key cannot change settings flagged `sensitive` (403); change those in the dashboard. A mismatch
    /// with `expected` fails with 409 `setting_conflict`. `PATCH /v1/accounts/{id}/settings`
    pub fn update(&self, account_id: &str, params: UpdateAccountSettings) -> Call<AccountSettings> {
        let request = Request::patch(&["v1", "accounts", account_id, "settings"]).json(&params);
        Call::data(self.http, request)
    }

    /// Returns the change log of the settings, newest first, as a plain list (not a page). Continue with the `id`
    /// of the last entry as `starting_after`. `GET /v1/accounts/{id}/settings/audit`
    pub fn audit(&self, account_id: &str, params: ListSettingsAudit) -> Call<Vec<SettingsAuditEntry>> {
        let request = Request::get(&["v1", "accounts", account_id, "settings", "audit"]).query(&params);
        Call::data(self.http, request)
    }
}

/// The account activity API. Get it with [`Accounts::activity`].
#[derive(Debug, Clone, Copy)]
pub struct Activity<'a> {
    http: &'a HttpClient,
}

impl Activity<'_> {
    /// Returns one cursor page of the activity feed, newest first. Continue with `next_cursor` as
    /// `starting_after`; `None` means the end. Actions of platform operators are not listed.
    /// `GET /v1/accounts/{id}/activity`
    pub fn list(&self, account_id: &str, params: ListAccountActivity) -> Call<AccountActivityPage> {
        let actor_types = params
            .actor_type
            .as_ref()
            .map(|types| types.iter().map(ActivityActorType::as_str).collect::<Vec<_>>().join(","));
        let request = Request::get(&["v1", "accounts", account_id, "activity"])
            .query(&params)
            .query_param("actor_type", actor_types.as_deref().filter(|types| !types.is_empty()));
        Call::data(self.http, request)
    }

    /// Returns one activity event. `GET /v1/accounts/{id}/activity/{event_id}`
    pub fn retrieve(&self, account_id: &str, event_id: &str) -> Call<AccountActivityEvent> {
        Call::data(self.http, Request::get(&["v1", "accounts", account_id, "activity", event_id]))
    }
}

string_enum! {
    /// Country of an account.
    pub enum AccountCountry {
        /// United States.
        Us = "US",
        /// Türkiye.
        Tr = "TR",
    }
}

string_enum! {
    /// Time zone an account can be set to (IANA name).
    pub enum AccountTimezone {
        /// Europe/Istanbul.
        EuropeIstanbul = "Europe/Istanbul",
        /// Europe/London.
        EuropeLondon = "Europe/London",
        /// Europe/Berlin.
        EuropeBerlin = "Europe/Berlin",
        /// Europe/Paris.
        EuropeParis = "Europe/Paris",
        /// Europe/Moscow.
        EuropeMoscow = "Europe/Moscow",
        /// America/New_York.
        AmericaNewYork = "America/New_York",
        /// America/Chicago.
        AmericaChicago = "America/Chicago",
        /// America/Denver.
        AmericaDenver = "America/Denver",
        /// America/Los_Angeles.
        AmericaLosAngeles = "America/Los_Angeles",
        /// America/Sao_Paulo.
        AmericaSaoPaulo = "America/Sao_Paulo",
        /// Asia/Tokyo.
        AsiaTokyo = "Asia/Tokyo",
        /// Asia/Shanghai.
        AsiaShanghai = "Asia/Shanghai",
        /// Asia/Singapore.
        AsiaSingapore = "Asia/Singapore",
        /// Asia/Dubai.
        AsiaDubai = "Asia/Dubai",
        /// Asia/Kolkata.
        AsiaKolkata = "Asia/Kolkata",
        /// Asia/Bangkok.
        AsiaBangkok = "Asia/Bangkok",
        /// Australia/Sydney.
        AustraliaSydney = "Australia/Sydney",
        /// Australia/Melbourne.
        AustraliaMelbourne = "Australia/Melbourne",
        /// Africa/Johannesburg.
        AfricaJohannesburg = "Africa/Johannesburg",
        /// Africa/Cairo.
        AfricaCairo = "Africa/Cairo",
        /// Pacific/Auckland.
        PacificAuckland = "Pacific/Auckland",
        /// Pacific/Honolulu.
        PacificHonolulu = "Pacific/Honolulu",
        /// UTC.
        Utc = "UTC",
    }
}

/// A merchant account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Account {
    /// Account id.
    pub id: String,
    /// Workspace the account belongs to.
    #[serde(default)]
    pub workspace_id: Option<String>,
    /// Display name.
    pub name: String,
    /// Country of the account.
    pub country: AccountCountry,
    /// Default currency.
    pub currency: Currency,
    /// IANA time zone, for example `Europe/Istanbul`.
    pub timezone: String,
    /// Sandbox accounts: the live account this one belongs to.
    #[serde(default)]
    pub prod_account_id: Option<String>,
    /// Whether the account is deleted.
    #[serde(default)]
    pub deleted: bool,
    /// Your key-value data.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the account was created, ISO 8601.
    pub created_at: String,
    /// When the account last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// Parameters of `account().update(..)`. Fields left unset keep their value.
    pub struct UpdateAccount {
        /// Display name.
        name: String,
        /// Country.
        country: AccountCountry,
        /// Default currency.
        currency: Currency,
        /// Time zone.
        timezone: AccountTimezone,
        /// Merged into the stored metadata: keys you send overwrite, other keys stay.
        metadata: Metadata,
    }
}

string_enum! {
    /// Which data a settings response describes.
    pub enum SettingsMode {
        /// Live data.
        Live = "live",
        /// Sandbox data.
        Sandbox = "sandbox",
    }
}

/// Every setting of an account for one mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AccountSettings {
    /// The mode the values belong to: the mode of the key.
    pub mode: SettingsMode,
    /// The settings.
    #[serde(default)]
    pub settings: Vec<AccountSetting>,
}

/// One setting with its value, default and constraints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AccountSetting {
    /// Setting key, for example `currencies.default`.
    pub key: String,
    /// Group the setting is shown in.
    pub group: String,
    /// Value type, for example `number`, `boolean` or `enum`.
    pub r#type: String,
    /// Human-readable name.
    pub label: String,
    /// What the setting does.
    pub description: String,
    /// The effective value.
    #[serde(default)]
    pub value: Value,
    /// The value when not overridden.
    #[serde(default)]
    pub default: Value,
    /// Whether the account overrides the default.
    #[serde(default)]
    pub is_overridden: bool,
    /// Constraints of the value.
    #[serde(default)]
    pub schema: Option<SettingSchema>,
    /// Highest value the platform allows this account, for numeric settings.
    #[serde(default)]
    pub ceiling: Option<f64>,
    /// Whether the setting is sensitive. A secret key cannot change a sensitive setting.
    #[serde(default)]
    pub sensitive: bool,
    /// When the override was last changed, ISO 8601. `None` when not overridden.
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Who last changed the override.
    #[serde(default)]
    pub updated_by: Option<String>,
    /// Extra hints for showing the setting.
    #[serde(default)]
    pub hints: Option<Value>,
}

/// Constraints of a setting value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SettingSchema {
    /// Smallest allowed number.
    #[serde(default)]
    pub min: Option<f64>,
    /// Largest allowed number.
    #[serde(default)]
    pub max: Option<f64>,
    /// Step between allowed numbers.
    #[serde(default)]
    pub step: Option<f64>,
    /// Unit of the number, for example `seconds`.
    #[serde(default)]
    pub unit: Option<String>,
    /// Allowed values of an enum setting.
    #[serde(default)]
    pub options: Option<Vec<String>>,
}

params! {
    /// Parameters of `account().settings().update(..)`.
    pub struct UpdateAccountSettings {
        required {
            /// Setting key to new value. `Value::Null` resets the key to its default. All or nothing.
            changes: serde_json::Map<String, Value>,
        }
        /// Setting key to the `updated_at` you last read (`None` when it was not overridden). A mismatch fails
        /// with 409 `setting_conflict`.
        expected: std::collections::BTreeMap<String, Option<String>>,
    }
}

params! {
    /// Filters of `account().settings().audit(..)`.
    pub struct ListSettingsAudit {
        /// Only entries of this setting key.
        key: String,
        /// Number of entries, 1 to 100.
        limit: u32,
        /// Cursor: the `id` of the last entry of the previous call.
        starting_after: String,
    }
}

string_enum! {
    /// What a settings change did.
    pub enum SettingsAuditAction {
        /// A value was set.
        Updated = "settings.updated",
        /// A value was reset to its default.
        Reset = "settings.reset",
    }
}

string_enum! {
    /// Who changed a setting.
    pub enum SettingsAuditActorType {
        /// A dashboard user.
        User = "user",
        /// An API key.
        ApiKey = "api_key",
        /// The platform.
        System = "system",
    }
}

/// One change of a setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SettingsAuditEntry {
    /// Entry id.
    pub id: String,
    /// Account of the setting.
    pub account_id: String,
    /// Who made the change.
    pub actor_type: SettingsAuditActorType,
    /// Id of the user, key or system process.
    pub actor_id: String,
    /// What the change did.
    pub action: SettingsAuditAction,
    /// Always `account_setting`.
    pub resource_type: String,
    /// The setting key.
    pub resource_id: String,
    /// Scope of the change, for example `account`.
    pub scope_type: String,
    /// Id of the scope.
    pub scope_id: String,
    /// Value before the change.
    #[serde(default)]
    pub before: Value,
    /// Value after the change.
    #[serde(default)]
    pub after: Value,
    /// Request that made the change.
    #[serde(default)]
    pub request_id: Option<String>,
    /// When the change was made, ISO 8601.
    pub created_at: String,
}

string_enum! {
    /// Category of an activity event.
    pub enum ActivityCategory {
        /// Reads and sign-ins.
        Access = "ACCESS",
        /// Changes to resources.
        Change = "CHANGE",
        /// Security-relevant events.
        Security = "SECURITY",
        /// Billing events.
        Billing = "BILLING",
        /// Platform processes.
        System = "SYSTEM",
        /// Actions of the platform on the account.
        Admin = "ADMIN",
    }
}

string_enum! {
    /// Outcome of an activity event.
    pub enum ActivityOutcome {
        /// The action succeeded.
        Success = "SUCCESS",
        /// The action failed.
        Failure = "FAILURE",
        /// The action was refused.
        Denied = "DENIED",
    }
}

string_enum! {
    /// Severity of an activity event.
    pub enum ActivitySeverity {
        /// Routine.
        Info = "INFO",
        /// Worth a look.
        Notice = "NOTICE",
        /// Possibly a problem.
        Warning = "WARNING",
        /// Needs attention.
        Critical = "CRITICAL",
    }
}

string_enum! {
    /// Type of the actor of an activity event.
    pub enum ActivityActorType {
        /// A dashboard user.
        User = "USER",
        /// A secret key.
        ApiKey = "API_KEY",
        /// A publishable key.
        PublishableKey = "PUBLISHABLE_KEY",
        /// A partner acting on the account.
        Partner = "PARTNER",
        /// The platform.
        Operator = "OPERATOR",
        /// A platform process.
        System = "SYSTEM",
        /// A customer of the account.
        Customer = "CUSTOMER",
        /// An anonymous caller.
        Public = "PUBLIC",
    }
}

/// One event of the activity feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AccountActivityEvent {
    /// Event id.
    pub id: String,
    /// When it happened, ISO 8601.
    pub occurred_at: String,
    /// Action name, for example `payment_link.create`.
    pub action: String,
    /// Category of the event.
    pub category: ActivityCategory,
    /// Outcome of the action.
    pub outcome: ActivityOutcome,
    /// Severity of the event.
    pub severity: ActivitySeverity,
    /// What happened, in plain words.
    pub description: String,
    /// Who did it.
    #[serde(default)]
    pub actor: Option<ActivityActor>,
    /// The resource acted on.
    #[serde(default)]
    pub resource: Option<ActivityResource>,
    /// A second resource the action pointed at.
    #[serde(default)]
    pub target: Option<ActivityTarget>,
    /// Permission the action needed.
    #[serde(default)]
    pub permission: Option<String>,
    /// Why the action was refused or taken.
    #[serde(default)]
    pub reason: Option<String>,
    /// Field changes of the action.
    #[serde(default)]
    pub changes: Option<Vec<ActivityChange>>,
    /// Request that caused the event.
    #[serde(default)]
    pub request_id: Option<String>,
}

/// Who did an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActivityActor {
    /// Type of the actor.
    pub r#type: ActivityActorType,
    /// Set only for the account's own keys; other actor ids stay hidden.
    #[serde(default)]
    pub id: Option<String>,
    /// Masked label of the actor. Platform actions show as the platform.
    #[serde(default)]
    pub label: Option<String>,
}

/// The resource of an activity event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActivityResource {
    /// Resource type, for example `payment`.
    pub r#type: String,
    /// Resource id.
    #[serde(default)]
    pub id: Option<String>,
    /// Readable label of the resource.
    #[serde(default)]
    pub label: Option<String>,
}

/// A second resource an action pointed at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActivityTarget {
    /// Resource type.
    pub r#type: String,
    /// Resource id.
    #[serde(default)]
    pub id: Option<String>,
}

/// One field change of an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActivityChange {
    /// Path of the field, for example `metadata.order_id`.
    pub path: String,
    /// Value before.
    #[serde(default)]
    pub before: Value,
    /// Value after.
    #[serde(default)]
    pub after: Value,
}

/// One cursor page of the activity feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AccountActivityPage {
    /// The events, newest first.
    #[serde(default)]
    pub entries: Vec<AccountActivityEvent>,
    /// Pass as `starting_after` to read on. `None` means there are no more events.
    #[serde(default)]
    pub next_cursor: Option<String>,
}

params! {
    /// Filters of `account().activity().list(..)`.
    pub struct ListAccountActivity {
        query {
            /// Any of these actor types matches. Sent comma-separated.
            actor_type: Vec<ActivityActorType>,
        }
        /// Exact action name, for example `payment_link.create`.
        action: String,
        /// Only events of this resource type.
        resource_type: String,
        /// Only events of this resource.
        resource_id: String,
        /// From this moment, ISO 8601 with an offset, for example `2026-01-01T00:00:00Z`.
        from: String,
        /// Up to this moment, ISO 8601 with an offset.
        to: String,
        /// Cursor: the `next_cursor` of the previous page.
        starting_after: String,
        /// Number of events, 1 to 100. The API default is 50.
        limit: u32,
        /// Only events of this actor, for example an API key id.
        actor_id: String,
    }
}
