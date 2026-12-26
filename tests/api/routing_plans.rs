use hsrcpay::payments::PaymentRoutingOrigin;
use hsrcpay::routing_plans::{ListRoutingPlansParams, RetrieveRoutingPlanParams};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::charges::charge;
use crate::common::{client, ok, only_request, page, pairs, query};

pub fn step() -> Value {
    json!({
        "configId": "ppc_test_1",
        "providerIdentifier": "stripe",
        "methodKey": "card:visa",
        "operation": "sale",
        "captureMode": "native",
        "customerAction": "three_ds",
        "estimatedCostMinor": "75",
        "preconditions": ["after_verified_three_ds_soft_decline"],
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
        "routing_origin": "POLICY",
    })
}

#[tokio::test]
async fn retrieve_reads_one_plan_with_its_candidates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-plans/rp_test_1"))
        .respond_with(ok(routing_plan()))
        .mount(&server)
        .await;

    let plan = client(&server).routing_plans().retrieve("rp_test_1", RetrieveRoutingPlanParams::new()).await.unwrap();
    assert_eq!(plan.routing_origin, PaymentRoutingOrigin::Policy);
    assert_eq!(plan.request_id, None);
    assert_eq!(plan.current_index, 0.0);
    assert_eq!(plan.charges, None);
    assert_eq!(plan.payment, None);
    assert_eq!(plan.metadata["rejected"][0]["reason"], "currency_not_supported");
    assert_eq!(plan.candidates[0]["configId"], "ppc_test_1");
    assert_eq!(plan.candidates[0]["estimatedCostMinor"], "75");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_sends_the_expansions() {
    let server = MockServer::start().await;
    let mut body = routing_plan();
    body["charges"] = json!([charge()]);
    body["payment"] = plan_payment();
    Mock::given(method("GET")).and(path("/v1/routing-plans/rp_test_1")).respond_with(ok(body)).mount(&server).await;

    let params = RetrieveRoutingPlanParams::new().include_charges(true).include_payment(true).include_attempts(false);
    let plan = client(&server).routing_plans().retrieve("rp_test_1", params).await.unwrap();
    assert_eq!(plan.charges.unwrap()[0].id, "ch_test_1");
    let payment = plan.payment.unwrap();
    assert_eq!(payment.status, "SUCCEEDED");
    assert_eq!(payment.routing_origin, Some(PaymentRoutingOrigin::Policy));

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[("include_attempts", "false"), ("include_charges", "true"), ("include_payment", "true")])
    );
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-plans"))
        .respond_with(page(vec![routing_plan()]))
        .mount(&server)
        .await;

    let params = ListRoutingPlansParams::new().account_id("acc_test_1").include_attempts(true);
    let plans = client(&server).routing_plans().list(params).await.unwrap();
    assert_eq!(plans.data[0].id, "rp_test_1");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1"), ("include_attempts", "true")]));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = routing_plan();
    newer["routing_origin"] = json!("COPILOT");
    newer["kind"] = json!("confirm");
    newer["candidates"][0]["customerAction"] = json!("biometric");
    newer["candidates"][0]["newField"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let plan = client(&server).routing_plans().retrieve("rp_test_1", RetrieveRoutingPlanParams::new()).await.unwrap();
    assert_eq!(plan.routing_origin, PaymentRoutingOrigin::Unknown("COPILOT".into()));
    assert_eq!(plan.candidates[0]["customerAction"], "biometric");
}
