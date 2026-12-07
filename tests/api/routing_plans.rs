use hsrcpay::charges::{CaptureMode, CustomerAction};
use hsrcpay::payments::PaymentStatus;
use hsrcpay::routing_plans::{ListRoutingPlans, RetrieveRoutingPlan, RoutingOrigin, StepPrecondition};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::charges::charge;
use crate::common::{client, ok, only_request, page, query};

pub fn step() -> Value {
    json!({
        "configId": "ppc_test_1",
        "providerIdentifier": "stripe",
        "family": "stripe",
        "methodKey": "card:visa",
        "operation": "sale",
        "captureMode": "native",
        "customerAction": "three_ds",
        "cardFlow": "direct",
        "installments": null,
        "estimatedCostMinor": "75",
        "definitionHash": "h1",
        "preconditions": ["after_verified_three_ds_soft_decline"],
        "timeout": 30000,
    })
}

pub fn routing_plan() -> Value {
    json!({
        "object": "routing_plan",
        "id": "rp_test_1",
        "account_id": "acc_test_1",
        "payment_id": "pmt_test_1",
        "request_id": null,
        "trace_id": "tr_1",
        "current_index": 0,
        "routing_origin": "POLICY",
        "candidates": [step()],
        "metadata": { "rejected": [{ "configId": "ppc_test_2", "reason": "currency_not_supported" }] },
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn plan_payment() -> Value {
    json!({
        "object": "payment",
        "id": "pmt_test_1",
        "account_id": "acc_test_1",
        "customer_id": null,
        "amount": 2500,
        "currency": "USD",
        "status": "SUCCEEDED",
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "checkout_session_id": null,
        "installments": null,
        "routing_origin": "POLICY",
    })
}

#[tokio::test]
async fn retrieve_reads_one_plan_with_its_steps() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-plans/rp_test_1"))
        .respond_with(ok(routing_plan()))
        .mount(&server)
        .await;

    let plan = client(&server).routing_plans().retrieve("rp_test_1").await.unwrap();
    assert_eq!(plan.routing_origin, RoutingOrigin::Policy);
    assert_eq!(plan.request_id, None);
    assert_eq!(plan.charges, None);
    assert_eq!(plan.metadata["rejected"][0]["reason"], "currency_not_supported");
    let steps = plan.steps().unwrap();
    assert_eq!(steps[0].config_id, "ppc_test_1");
    assert_eq!(steps[0].capture_mode, Some(CaptureMode::Native));
    assert_eq!(steps[0].customer_action, Some(CustomerAction::ThreeDs));
    assert_eq!(steps[0].estimated_cost_minor.as_deref(), Some("75"));
    assert_eq!(steps[0].preconditions, [StepPrecondition::AfterVerifiedThreeDsSoftDecline]);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_sends_the_expansions() {
    let server = MockServer::start().await;
    let mut body = routing_plan();
    body["charges"] = json!([charge()]);
    body["payment"] = plan_payment();
    Mock::given(method("GET")).and(path("/v1/routing-plans/rp_test_1")).respond_with(ok(body)).mount(&server).await;

    let params = RetrieveRoutingPlan::new().include_charges(true).include_payment(true).include_attempts(false);
    let plan = client(&server).routing_plans().retrieve_with("rp_test_1", params).await.unwrap();
    assert_eq!(plan.charges.unwrap()[0].id, "ch_test_1");
    assert_eq!(plan.payment.unwrap().status, PaymentStatus::Succeeded);

    let request = only_request(&server).await;
    let expected = [("include_charges", "true"), ("include_payment", "true")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-plans"))
        .respond_with(page(vec![routing_plan()]))
        .mount(&server)
        .await;

    let params = ListRoutingPlans::new().limit(5u32).account_id("acc_test_1").include_attempts(true);
    let plans = client(&server).routing_plans().list(params).await.unwrap();
    assert_eq!(plans.data[0].id, "rp_test_1");

    let request = only_request(&server).await;
    let expected = [("account_id", "acc_test_1"), ("include_attempts", "true"), ("limit", "5")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = routing_plan();
    newer["routing_origin"] = json!("COPILOT");
    newer["kind"] = json!("confirm");
    newer["candidates"][0]["customerAction"] = json!("biometric");
    newer["candidates"][0]["preconditions"] = json!(["after_something_new"]);
    newer["candidates"][0]["newField"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let plan = client(&server).routing_plans().retrieve("rp_test_1").await.unwrap();
    assert_eq!(plan.routing_origin, RoutingOrigin::Unknown("COPILOT".into()));
    let steps = plan.steps().unwrap();
    assert_eq!(steps[0].customer_action, Some(CustomerAction::Unknown("biometric".into())));
    assert_eq!(steps[0].preconditions, [StepPrecondition::Unknown("after_something_new".into())]);
}
