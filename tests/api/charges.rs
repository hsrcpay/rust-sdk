use hsrcpay::Currency;
use hsrcpay::charges::{ListChargesParams, ListChargesParamsOrderBy, RetrieveChargeParams};
use hsrcpay::payments::{
    ListPaymentsParamsCustomerOp, ListPaymentsParamsOrderDirection, ListPaymentsParamsStatus,
    PaymentChargeAttemptReason, PaymentChargeCaptureMode, PaymentChargeCustomerAction, PaymentChargeOperation,
    PaymentChargeStatus, PaymentRoutingOrigin,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, page, pairs, query};

pub fn attempt() -> Value {
    json!({
        "charge_id": "ch_test_1",
        "attempt_no": 1,
        "attempt_reason": "INITIAL",
        "customer_action": "three_ds",
        "three_ds_status": null,
        "decline_class": "soft",
        "decline_code": "insufficient_funds",
        "provider_decline_code": "51",
        "retryable": true,
    })
}

pub fn charge() -> Value {
    json!({
        "object": "charge",
        "id": "ch_test_1",
        "payment_id": "pmt_test_1",
        "payment_method_id": "pm_test_1",
        "customer_id": null,
        "account_id": "acc_test_1",
        "product_id": null,
        "price_id": null,
        "status": "DECLINED",
        "amount": 2500,
        "authorized_amount": 0,
        "captured_amount": 0,
        "refunded_amount": 0,
        "currency": "TRY",
        "installments": 1,
        "security": null,
        "transaction": { "id": "tx_1" },
        "exchanges": [],
        "details": {},
        "performance": { "duration": 812 },
        "metadata": {},
        "routing_plan_id": "rp_test_1",
        "routing_origin": "AUTOPILOT",
        "attempt_no": 1,
        "previous_charge_id": null,
        "attempt_reason": "INITIAL",
        "decline_class": "soft",
        "provider_identifier": "stripe",
        "payment_provider_config_id": "ppc_test_1",
        "method_key": "card:visa",
        "operation": "sale",
        "capture_mode": "native",
        "customer_action": "three_ds",
        "definition_hash": "h1",
        "execution": { "configId": "ppc_test_1" },
        "quote": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "completed_at": "2026-06-13T09:10:40.232Z",
        "superseded_at": null,
        "attempt": attempt(),
    })
}

fn attempt_details() -> Value {
    json!({
        "authorizations": [{
            "object": "charge_authorization", "id": "auth_1", "status": "DECLINED", "amount": 2500,
            "response_message": "Insufficient funds", "liability_shift": true,
        }],
        "captures": [],
        "three_ds_challenges": [{ "object": "charge_three_ds_challenge", "id": "tds_1", "cavv": "AAAB" }],
    })
}

#[tokio::test]
async fn retrieve_reads_one_charge() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/charges/ch_test_1")).respond_with(ok(charge())).mount(&server).await;

    let charge = client(&server).charges().retrieve("ch_test_1", RetrieveChargeParams::new()).await.unwrap();
    assert_eq!(charge.status, PaymentChargeStatus::Declined);
    assert_eq!(charge.currency, Currency::Try);
    assert_eq!(charge.amount, 2500.0);
    assert_eq!(charge.routing_origin, Some(PaymentRoutingOrigin::Autopilot));
    assert_eq!(charge.operation, PaymentChargeOperation::Sale);
    assert_eq!(charge.capture_mode, PaymentChargeCaptureMode::Native);
    assert_eq!(charge.customer_action, PaymentChargeCustomerAction::ThreeDs);
    assert_eq!(charge.decline_class.as_deref(), Some("soft"));
    assert_eq!(charge.performance.unwrap().duration, Some(812.0));
    assert_eq!(charge.execution["configId"], "ppc_test_1");
    let attempt = charge.attempt.unwrap();
    assert_eq!(attempt.decline_code.as_deref(), Some("insufficient_funds"));
    assert_eq!(attempt.attempt_reason, PaymentChargeAttemptReason::Initial);
    assert!(attempt.retryable);
    assert_eq!(charge.attempt_details, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_can_ask_for_attempt_details() {
    let server = MockServer::start().await;
    let mut body = charge();
    body["attempt_details"] = attempt_details();
    Mock::given(method("GET")).and(path("/v1/charges/ch_test_1")).respond_with(ok(body)).mount(&server).await;

    let charge = client(&server)
        .charges()
        .retrieve("ch_test_1", RetrieveChargeParams::new().include_attempt_details(true))
        .await
        .unwrap();
    let details = charge.attempt_details.unwrap();
    assert_eq!(details.authorizations[0]["status"], "DECLINED");
    assert_eq!(details.authorizations[0]["response_message"], "Insufficient funds");
    assert!(details.captures.is_empty());
    assert_eq!(details.three_ds_challenges[0]["cavv"], "AAAB");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("include_attempt_details", "true")]));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/charges")).respond_with(page(vec![charge()])).mount(&server).await;

    let params = ListChargesParams::new()
        .account_id("acc_test_1")
        .status(ListPaymentsParamsStatus::String("FAILED,DECLINED".into()))
        .decline_class(ListPaymentsParamsStatus::List(vec!["hard".into(), "soft".into()]))
        .amount_gte(1000)
        .amount_lt(5000)
        .provider("str")
        .provider_op(ListPaymentsParamsCustomerOp::StartsWith)
        .created_from("2026-06-01T00:00:00Z")
        .order_by(ListChargesParamsOrderBy::CreatedAt)
        .order_direction(ListPaymentsParamsOrderDirection::Desc);
    let charges = client(&server).charges().list(params).await.unwrap();
    assert_eq!(charges.data[0].id, "ch_test_1");

    let request = only_request(&server).await;
    let expected = pairs(&[
        ("account_id", "acc_test_1"),
        ("amount_gte", "1000"),
        ("amount_lt", "5000"),
        ("created_from", "2026-06-01T00:00:00Z"),
        ("decline_class", "hard"),
        ("decline_class", "soft"),
        ("order_by", "created_at"),
        ("order_direction", "desc"),
        ("provider", "str"),
        ("provider_op", "starts_with"),
        ("status", "FAILED,DECLINED"),
    ]);
    assert_eq!(query(&request), expected);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = charge();
    newer["status"] = json!("ON_HOLD");
    newer["customer_action"] = json!("biometric");
    newer["decline_class"] = json!("velocity");
    newer["a_new_field"] = json!([1, 2]);
    newer["attempt"]["new_flag"] = json!(true);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let charge = client(&server).charges().retrieve("ch_test_1", RetrieveChargeParams::new()).await.unwrap();
    assert_eq!(charge.status, PaymentChargeStatus::Unknown("ON_HOLD".into()));
    assert_eq!(charge.customer_action, PaymentChargeCustomerAction::Unknown("biometric".into()));
    assert_eq!(charge.decline_class.as_deref(), Some("velocity"));
}
