use hsrcpay::ErrorKind;
use hsrcpay::webhooks::{
    self, CreateWebhook, ListWebhookDeliveries, ListWebhooks, UpdateWebhook, WebhookDeliveryAttemptStatus,
    WebhookDeliveryStatus,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, created, ok, only_request, page, query};

fn webhook() -> Value {
    json!({
        "object": "webhook",
        "id": "wh_test_1",
        "account_id": "ac_test_1",
        "endpoint": "https://example.com/hooks",
        "enabled_events": ["payment.succeeded", "refund.succeeded"],
        "secret": "whsec_***abcdef",
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn delivery() -> Value {
    json!({
        "object": "webhook_delivery",
        "id": "whd_test_1",
        "webhook_id": "wh_test_1",
        "event_id": "ev_test_1",
        "event_type": "payment.succeeded",
        "status": "FAILED",
        "attempts": 2,
        "next_retry_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "delivery_attempts": [{
            "object": "webhook_delivery_attempt",
            "id": "wha_test_1",
            "delivery_id": "whd_test_1",
            "status": "FAILED",
            "response_code": 500,
            "response_body": "boom",
            "response_body_length": 4,
            "fail_reason": "Internal Server Error",
            "created_at": "2026-06-13T09:09:18.120Z",
            "updated_at": "2026-06-13T09:09:18.120Z",
        }, {
            "object": "webhook_delivery_attempt",
            "id": "wha_test_0",
            "delivery_id": "whd_test_1",
            "status": "FAILED",
            "response_code": null,
            "response_body": null,
            "response_body_length": null,
            "fail_reason": "connect ECONNREFUSED",
            "created_at": "2026-06-13T09:08:18.120Z",
            "updated_at": "2026-06-13T09:08:18.120Z",
        }],
        "webhook": webhook(),
    })
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn list_returns_a_plain_array() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/webhooks")).respond_with(ok(json!([webhook()]))).mount(&server).await;

    let webhooks = client(&server).webhooks().list(ListWebhooks::new().account_id("ac_test_1")).await.unwrap();
    assert_eq!(webhooks.len(), 1);
    assert_eq!(webhooks[0].endpoint, "https://example.com/hooks");
    assert_eq!(webhooks[0].enabled_events.len(), 2);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn create_sends_the_body_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/webhooks")).respond_with(created(webhook())).mount(&server).await;

    let params =
        CreateWebhook::new("https://example.com/hooks", vec!["payment.succeeded".to_owned()]).account_id("ac_test_1");
    let webhook = client(&server).webhooks().create(params).await.unwrap();
    assert_eq!(webhook.id, "wh_test_1");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({ "endpoint": "https://example.com/hooks", "enabled_events": ["payment.succeeded"] })
    );
}

#[tokio::test]
async fn retrieve_reads_one_webhook() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/webhooks/wh_test_1")).respond_with(ok(webhook())).mount(&server).await;

    let webhook = client(&server).webhooks().retrieve("wh_test_1").await.unwrap();
    assert_eq!(webhook.account_id, "ac_test_1");
    assert_eq!(webhook.secret, "whsec_***abcdef");
}

#[tokio::test]
async fn update_sends_only_the_given_fields_and_hides_the_secret_in_debug() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).and(path("/v1/webhooks/wh_test_1")).respond_with(ok(webhook())).mount(&server).await;

    let params =
        UpdateWebhook::new().enabled_events(vec!["refund.succeeded".to_owned()]).secret("whsec_new_super_secret");
    let debug = format!("{params:?}");
    assert!(!debug.contains("super_secret"), "{debug}");

    client(&server).webhooks().update("wh_test_1", params).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "enabled_events": ["refund.succeeded"], "secret": "whsec_new_super_secret" }));
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/webhooks/wh_test_1"))
        .respond_with(ok(Value::Null))
        .mount(&server)
        .await;

    client(&server).webhooks().delete("wh_test_1").await.unwrap();
    assert_eq!(only_request(&server).await.method.as_str(), "DELETE");
}

#[tokio::test]
async fn secret_returns_the_raw_secret_and_hides_it_in_debug() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/webhooks/wh_test_1/secret"))
        .respond_with(ok(json!({ "webhook_id": "wh_test_1", "secret": "whsec_raw_value" })))
        .mount(&server)
        .await;

    let secret = client(&server).webhooks().secret("wh_test_1").await.unwrap();
    assert_eq!(secret.secret, "whsec_raw_value");
    let debug = format!("{secret:?}");
    assert!(!debug.contains("whsec_raw_value"), "{debug}");
    assert!(debug.contains("wh_test_1"), "{debug}");
}

#[tokio::test]
async fn deliveries_list_sends_the_filters() {
    let server = MockServer::start().await;
    let mut listed = delivery();
    listed.as_object_mut().unwrap().remove("delivery_attempts");
    listed.as_object_mut().unwrap().remove("webhook");
    Mock::given(method("GET"))
        .and(path("/v1/webhooks/deliveries"))
        .respond_with(page(vec![listed]))
        .mount(&server)
        .await;

    let params = ListWebhookDeliveries::new().webhook_id("wh_test_1").page(2u32).limit(10u32);
    let deliveries = client(&server).webhooks().deliveries().list(params).await.unwrap();
    assert_eq!(deliveries.data[0].status, WebhookDeliveryStatus::Failed);
    assert_eq!(deliveries.data[0].delivery_attempts, None);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("limit", "10"), ("page", "2"), ("webhook_id", "wh_test_1")]));
}

#[tokio::test]
async fn deliveries_retrieve_reads_attempts_and_webhook() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/webhooks/deliveries/whd_test_1"))
        .respond_with(ok(delivery()))
        .mount(&server)
        .await;

    let delivery = client(&server).webhooks().deliveries().retrieve("whd_test_1").await.unwrap();
    assert_eq!(delivery.attempts, 2);
    assert_eq!(delivery.next_retry_at, None);
    let attempts = delivery.delivery_attempts.unwrap();
    assert_eq!(attempts[0].status, WebhookDeliveryAttemptStatus::Failed);
    assert_eq!(attempts[0].response_code, Some(500));
    assert_eq!(attempts[1].response_body, None);
    assert_eq!(delivery.webhook.unwrap().id, "wh_test_1");
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = delivery();
    newer["status"] = json!("PAUSED");
    newer["delivery_attempts"][0]["status"] = json!("SKIPPED");
    newer["a_new_field"] = json!({ "nested": true });
    newer["webhook"]["new_flag"] = json!(true);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let delivery = client(&server).webhooks().deliveries().retrieve("whd_test_1").await.unwrap();
    assert_eq!(delivery.status, WebhookDeliveryStatus::Unknown("PAUSED".into()));
    assert_eq!(delivery.delivery_attempts.unwrap()[0].status, WebhookDeliveryAttemptStatus::Unknown("SKIPPED".into()));
}

// ---------- signature verification ----------

const SECRET: &str = "whsec_test_secret";
const PAYLOAD: &str = r#"{"id":"ev_test_1","event":"payment.succeeded","metadata":{"accountId":"ac_test_1","subjectId":"pmt_test_1","subjectType":"payment"},"createdAt":"2026-06-13T09:10:40.232Z","sandboxMode":true,"data":{"object":{"object":"payment","id":"pmt_test_1","amount":"125000"}}}"#;
// printf '%s' "$PAYLOAD" | openssl dgst -sha256 -hmac 'whsec_test_secret'
const SIGNATURE: &str = "sha256=a9bfa3f6a4c8a8034607792ed0b996b9fc33d011aac3bbb7eba4d46bb47e1178";

#[test]
fn the_header_name_matches_the_api() {
    assert_eq!(webhooks::SIGNATURE_HEADER, "X-Hsrcpay-Signature");
}

#[test]
fn a_valid_signature_verifies_and_builds_the_event() {
    assert!(webhooks::verify_signature(PAYLOAD.as_bytes(), Some(SIGNATURE), SECRET).unwrap());

    let event = webhooks::construct_event(PAYLOAD.as_bytes(), Some(SIGNATURE), SECRET).unwrap();
    assert_eq!(event.id, "ev_test_1");
    assert_eq!(event.event, "payment.succeeded");
    assert_eq!(event.metadata.account_id, "ac_test_1");
    assert_eq!(event.metadata.subject_id, "pmt_test_1");
    assert_eq!(event.metadata.subject_type, "payment");
    assert_eq!(event.created_at, "2026-06-13T09:10:40.232Z");
    assert!(event.sandbox_mode);
    assert_eq!(event.data.object["amount"], "125000");
}

#[test]
fn a_tampered_body_is_refused() {
    let tampered = PAYLOAD.replace("125000", "999999");
    assert!(!webhooks::verify_signature(tampered.as_bytes(), Some(SIGNATURE), SECRET).unwrap());
    let error = webhooks::construct_event(tampered.as_bytes(), Some(SIGNATURE), SECRET).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::WebhookSignature);
}

#[test]
fn a_wrong_secret_is_refused() {
    assert!(!webhooks::verify_signature(PAYLOAD.as_bytes(), Some(SIGNATURE), "whsec_other").unwrap());
}

#[test]
fn a_missing_header_is_refused() {
    assert!(!webhooks::verify_signature(PAYLOAD.as_bytes(), None, SECRET).unwrap());
    let error = webhooks::construct_event(PAYLOAD.as_bytes(), None, SECRET).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::WebhookSignature);
}

#[test]
fn a_wrong_prefix_or_malformed_hex_is_refused() {
    let digest = SIGNATURE.trim_start_matches("sha256=");
    for signature in [
        digest.to_owned(),
        format!("sha1={digest}"),
        format!("SHA256={digest}"),
        format!("sha256={}", &digest[..62]),
        format!("sha256={digest}00"),
        "sha256=zz".to_owned(),
        "sha256=".to_owned(),
        String::new(),
    ] {
        assert!(!webhooks::verify_signature(PAYLOAD.as_bytes(), Some(&signature), SECRET).unwrap(), "{signature}");
    }
}

#[test]
fn uppercase_hex_is_refused() {
    let upper = format!("sha256={}", SIGNATURE.trim_start_matches("sha256=").to_uppercase());
    assert!(!webhooks::verify_signature(PAYLOAD.as_bytes(), Some(&upper), SECRET).unwrap());
}

#[test]
fn an_empty_secret_is_a_validation_error() {
    let error = webhooks::verify_signature(PAYLOAD.as_bytes(), Some(SIGNATURE), "").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    let error = webhooks::construct_event(PAYLOAD.as_bytes(), Some(SIGNATURE), "").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
}

#[test]
fn a_signed_body_that_is_not_an_event_is_a_decode_error() {
    // printf '%s' 'not json' | openssl dgst -sha256 -hmac 'whsec_test_secret'
    let signature = "sha256=2ee090c3bf98beb42b74f0d7922a5e887b41c9fef07205cbbd1a04b0116d61fe";
    let error = webhooks::construct_event(b"not json", Some(signature), SECRET).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ResponseMismatch);
    assert!(matches!(error, hsrcpay::Error::Decode(_)));

    // printf '%s' '{"id":"ev_1"}' | openssl dgst -sha256 -hmac 'whsec_test_secret'
    let signature = "sha256=672424934eda78ae830983705eced3bd4fbf2716db7a3da4ca7e42787907f309";
    let error = webhooks::construct_event(br#"{"id":"ev_1"}"#, Some(signature), SECRET).unwrap_err();
    assert!(matches!(error, hsrcpay::Error::Decode(_)));
}

#[tokio::test]
async fn a_failed_call_keeps_the_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "message": "Webhook not found", "success": false,
            "error": { "code": 404, "message": "Webhook not found", "details": null },
        })))
        .mount(&server)
        .await;
    let error = client(&server).webhooks().retrieve("wh_missing").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
}
