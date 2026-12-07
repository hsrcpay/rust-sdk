use hsrcpay::Currency;
use hsrcpay::charges::{
    AuthorizationStatus, CaptureMode, ChargeAttemptReason, ChargeStatus, CustomerAction, DeclineClass, ListCharges,
    RetrieveCharge,
};
use hsrcpay::routing_plans::RoutingOrigin;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, page, query};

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
            "object": "charge_authorization",
            "id": "auth_1", "payment_id": "pmt_test_1", "charge_id": "ch_test_1",
            "status": "DECLINED", "amount": 2500, "currency": "TRY", "error": "51",
            "provider_reference": "pi_1", "auth_code": null, "rrn": null, "stan": null,
            "host_response_code": "51", "response_code": "51", "response_message": "Insufficient funds",
            "eci": "05", "cavv": null, "xid": null, "md_status": "1", "transaction_id": null,
            "ds_trans_id": null, "acs_trans_id": null, "three_ds_version": "2.2.0", "trans_status": "Y",
            "authentication_value": null, "liability_shift": true, "enrolled": "Y",
            "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
        }],
        "captures": [],
        "three_ds_challenges": [{
            "object": "charge_three_ds_challenge",
            "id": "tds_1", "payment_id": "pmt_test_1", "charge_id": "ch_test_1",
            "status": "AUTHENTICATED", "error_code": null, "error_message": null, "hsrcpay_comment": null,
            "provider_reference": null, "eci": "05", "cavv": "AAAB", "xid": null, "md_status": "1",
            "transaction_id": null, "ds_trans_id": "ds_1", "acs_trans_id": null, "three_ds_version": "2.2.0",
            "trans_status": "Y", "authentication_value": null, "liability_shift": true, "enrolled": "Y",
            "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
        }],
    })
}

#[tokio::test]
async fn retrieve_reads_one_charge() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/charges/ch_test_1")).respond_with(ok(charge())).mount(&server).await;

    let charge = client(&server).charges().retrieve("ch_test_1").await.unwrap();
    assert_eq!(charge.status, ChargeStatus::Declined);
    assert_eq!(charge.currency, Currency::Try);
    assert_eq!(charge.routing_origin, Some(RoutingOrigin::Autopilot));
    assert_eq!(charge.capture_mode, CaptureMode::Native);
    assert_eq!(charge.customer_action, CustomerAction::ThreeDs);
    assert_eq!(charge.performance.unwrap().duration, Some(812.0));
    let attempt = charge.attempt.unwrap();
    assert_eq!(attempt.decline_class, Some(DeclineClass::Soft));
    assert_eq!(attempt.attempt_reason, ChargeAttemptReason::Initial);
    assert!(attempt.retryable);
    assert_eq!(charge.attempt_details, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_asks_for_attempt_details() {
    let server = MockServer::start().await;
    let mut body = charge();
    body["attempt_details"] = attempt_details();
    Mock::given(method("GET")).and(path("/v1/charges/ch_test_1")).respond_with(ok(body)).mount(&server).await;

    let charge = client(&server)
        .charges()
        .retrieve_with("ch_test_1", RetrieveCharge::new().include_attempt_details(true))
        .await
        .unwrap();
    let details = charge.attempt_details.unwrap();
    let authorization = &details.authorizations[0];
    assert_eq!(authorization.status, AuthorizationStatus::Declined);
    assert_eq!(authorization.amount, Some(2500));
    assert_eq!(authorization.network.response_message.as_deref(), Some("Insufficient funds"));
    assert_eq!(authorization.three_ds.liability_shift, Some(true));
    assert_eq!(details.three_ds_challenges[0].three_ds.cavv.as_deref(), Some("AAAB"));

    let request = only_request(&server).await;
    assert_eq!(query(&request), [("include_attempt_details".to_owned(), "true".to_owned())]);
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/charges")).respond_with(page(vec![charge()])).mount(&server).await;

    let params = ListCharges::new().page(2u32).limit(10u32).account_id("acc_test_1");
    let charges = client(&server).charges().list(params).await.unwrap();
    assert_eq!(charges.data[0].id, "ch_test_1");

    let request = only_request(&server).await;
    let expected = [("account_id", "acc_test_1"), ("limit", "10"), ("page", "2")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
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

    let charge = client(&server).charges().retrieve("ch_test_1").await.unwrap();
    assert_eq!(charge.status, ChargeStatus::Unknown("ON_HOLD".into()));
    assert_eq!(charge.customer_action, CustomerAction::Unknown("biometric".into()));
    assert_eq!(charge.decline_class, Some(DeclineClass::Unknown("velocity".into())));
}
