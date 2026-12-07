//! Routing plans: the provider routing decision taken when a payment is confirmed.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::charges::{CaptureMode, Charge, ChargeOperation, CustomerAction};
use crate::http::{Call, HttpClient, Request};
use crate::payments::PaymentStatus;
use crate::{Client, Currency, Metadata, Page};

impl Client {
    /// Routing plans: `retrieve` and `list`.
    pub fn routing_plans(&self) -> RoutingPlans<'_> {
        RoutingPlans { http: self.http() }
    }
}

/// The routing plans API. Get it with [`Client::routing_plans`].
#[derive(Debug, Clone, Copy)]
pub struct RoutingPlans<'a> {
    http: &'a HttpClient,
}

impl RoutingPlans<'_> {
    /// Returns one routing plan. `GET /v1/routing-plans/{id}`
    pub fn retrieve(&self, routing_plan_id: &str) -> Call<RoutingPlan> {
        self.retrieve_with(routing_plan_id, RetrieveRoutingPlan::new())
    }

    /// Returns one routing plan, with the expansions in `params`. `GET /v1/routing-plans/{id}`
    pub fn retrieve_with(&self, routing_plan_id: &str, params: RetrieveRoutingPlan) -> Call<RoutingPlan> {
        Call::data(self.http, Request::get(&["v1", "routing-plans", routing_plan_id]).query(&params))
    }

    /// Returns one page of the routing plans of an account. `GET /v1/routing-plans`
    pub fn list(&self, params: ListRoutingPlans) -> Call<Page<RoutingPlan>> {
        Call::page(self.http, Request::get(&["v1", "routing-plans"]).query(&params))
    }
}

string_enum! {
    /// What decided the provider order of a routing plan.
    pub enum RoutingOrigin {
        /// No policy or no matching rule: cost order, then config id.
        Autopilot = "AUTOPILOT",
        /// A routing policy rule.
        Policy = "POLICY",
        /// `preferences.configIds` pinned the configs.
        Pinned = "PINNED",
    }
}

/// The provider routing decision of one confirm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RoutingPlan {
    /// Routing plan id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// The payment the plan was built for.
    pub payment_id: String,
    /// Request id of the confirm.
    #[serde(default)]
    pub request_id: Option<String>,
    /// Trace id of the confirm.
    #[serde(default)]
    pub trace_id: Option<String>,
    /// Index of the current step in `candidates`.
    pub current_index: u32,
    /// What decided the order.
    pub routing_origin: RoutingOrigin,
    /// Execution steps in run order, as stored. Read them typed with [`RoutingPlan::steps`].
    #[serde(default)]
    pub candidates: Value,
    /// Plan metadata; `rejected` lists the configs left out of the plan, with the reason.
    #[serde(default)]
    pub metadata: Value,
    /// When the plan was created, ISO 8601.
    pub created_at: String,
    /// When the plan last changed, ISO 8601.
    pub updated_at: String,
    /// Charges of the plan; present with `include_charges`.
    #[serde(default)]
    pub charges: Option<Vec<Charge>>,
    /// The payment of the plan; present with `include_payment`.
    #[serde(default)]
    pub payment: Option<RoutingPlanPayment>,
}

impl RoutingPlan {
    /// The `candidates` as typed execution steps.
    pub fn steps(&self) -> Result<Vec<ExecutionStep>, serde_json::Error> {
        Vec::<ExecutionStep>::deserialize(&self.candidates)
    }
}

/// One execution step of a routing plan: a provider config and how it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ExecutionStep {
    /// Provider config of the step.
    pub config_id: String,
    /// Provider, for example `stripe`.
    pub provider_identifier: String,
    /// Provider family.
    #[serde(default)]
    pub family: Option<String>,
    /// Method key with the processing network, for example `card:visa`.
    pub method_key: String,
    /// Provider operation.
    #[serde(default)]
    pub operation: Option<ChargeOperation>,
    /// How the charge is captured.
    #[serde(default)]
    pub capture_mode: Option<CaptureMode>,
    /// What the customer has to do.
    #[serde(default)]
    pub customer_action: Option<CustomerAction>,
    /// Cards: the flow of the step.
    #[serde(default)]
    pub card_flow: Option<String>,
    /// Installments of the step.
    #[serde(default)]
    pub installments: Option<u32>,
    /// Estimated cost in minor units, as a decimal string.
    #[serde(default)]
    pub estimated_cost_minor: Option<String>,
    /// Hash of the provider definition the step was planned with.
    #[serde(default)]
    pub definition_hash: Option<String>,
    /// The step runs only when one of these holds for the previous attempt (3D Secure fallbacks).
    #[serde(default)]
    pub preconditions: Vec<StepPrecondition>,
    /// Crypto steps: finality and tolerances the charge is judged by.
    #[serde(default)]
    pub crypto: Option<Value>,
    /// Provider call budget in milliseconds.
    #[serde(default)]
    pub timeout: Option<u64>,
}

string_enum! {
    /// When a later step of a routing plan may run.
    pub enum StepPrecondition {
        /// The 3D Secure step could not authenticate at all.
        AfterThreeDsUnavailable = "after_three_ds_unavailable",
        /// 3D Secure was verified, then the issuer soft declined.
        AfterVerifiedThreeDsSoftDecline = "after_verified_three_ds_soft_decline",
    }
}

/// The payment embedded in a routing plan (core fields only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RoutingPlanPayment {
    /// Payment id.
    pub id: String,
    /// Owning account.
    #[serde(default)]
    pub account_id: Option<String>,
    /// Customer of the payment.
    #[serde(default)]
    pub customer_id: Option<String>,
    /// Amount in minor units.
    pub amount: i64,
    /// Currency of the amount.
    pub currency: Currency,
    /// Status of the payment.
    pub status: PaymentStatus,
    /// Metadata of the payment.
    #[serde(default)]
    pub metadata: Metadata,
    /// When the payment was created, ISO 8601.
    pub created_at: String,
    /// When the payment last changed, ISO 8601.
    pub updated_at: String,
    /// Checkout session that created the payment.
    #[serde(default)]
    pub checkout_session_id: Option<String>,
    /// Number of installments.
    #[serde(default)]
    pub installments: Option<u32>,
    /// What decided the provider order of the last confirm.
    #[serde(default)]
    pub routing_origin: Option<RoutingOrigin>,
}

params! {
    /// Options of `routing_plans().retrieve_with(..)`.
    pub struct RetrieveRoutingPlan {
        /// Load the attempts of the plan. Accepted by the API; the response does not show them today.
        include_attempts: bool,
        /// Embed `charges`.
        include_charges: bool,
        /// Embed `payment`.
        include_payment: bool,
    }
}

params! {
    /// Filters of `routing_plans().list(..)`.
    pub struct ListRoutingPlans {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
        /// Load the attempts of each plan. Accepted by the API; the response does not show them today.
        include_attempts: bool,
        /// Embed `charges` on each plan.
        include_charges: bool,
        /// Embed `payment` on each plan.
        include_payment: bool,
    }
}
