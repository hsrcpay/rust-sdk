//! The webhook endpoints API, and signature verification of deliveries. `hsrcpay::webhooks` holds both: the
//! signature helpers and the endpoint types.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use hsrcpay::webhooks::{
    self, CreateWebhookParams, DEFAULT_TOLERANCE, ListWebhookDeliveriesParams, ListWebhooksParams, SIGNATURE_HEADERS,
    UpdateWebhookParams, WebhookEvent,
};
use hsrcpay::{Error, ErrorKind};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{assert_generated_idempotency_key, body, client, failure, ok, only_request, page, pairs, query};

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

#[tokio::test]
async fn list_returns_a_plain_array() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/webhooks")).respond_with(ok(json!([webhook()]))).mount(&server).await;

    let webhooks = client(&server).webhooks().list(Default::default()).await.unwrap();
    assert_eq!(webhooks.len(), 1);
    assert_eq!(webhooks[0].endpoint, "https://example.com/hooks");
    assert_eq!(webhooks[0].enabled_events.len(), 2);
    assert_eq!(webhooks[0].stats, None);
    assert!(query(&only_request(&server).await).is_empty());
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
async fn update_sends_a_put() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).and(path("/v1/webhooks/wh_test_1")).respond_with(ok(webhook())).mount(&server).await;

    client(&server).webhooks().update("wh_test_1", Default::default()).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(crate::common::body(&request), json!({}), "unset fields are left out");
}

#[tokio::test]
async fn create_posts_the_endpoint_and_events() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/webhooks")).respond_with(ok(webhook())).mount(&server).await;

    let params = CreateWebhookParams::new("https://example.com/hooks", vec!["payment.succeeded".to_owned()])
        .account_id("ac_test_1");
    let created = client(&server).webhooks().create(params).await.unwrap();
    assert_eq!(created.id, "wh_test_1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({ "endpoint": "https://example.com/hooks", "enabled_events": ["payment.succeeded"] })
    );
}

#[tokio::test]
async fn update_sends_the_set_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).and(path("/v1/webhooks/wh_test_1")).respond_with(ok(webhook())).mount(&server).await;

    let params = UpdateWebhookParams::new()
        .endpoint("https://example.com/v2")
        .enabled_events(vec!["refund.succeeded".to_owned()]);
    client(&server).webhooks().update("wh_test_1", params).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "endpoint": "https://example.com/v2", "enabled_events": ["refund.succeeded"] }));
}

#[tokio::test]
async fn list_and_deliveries_filter_by_account_and_webhook() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/webhooks")).respond_with(ok(json!([]))).mount(&server).await;
    client(&server).webhooks().list(ListWebhooksParams::new().account_id("ac_test_1")).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "ac_test_1")]));

    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/webhooks/deliveries")).respond_with(page(vec![])).mount(&server).await;
    let params = ListWebhookDeliveriesParams::new().account_id("ac_test_1").webhook_id("wh_test_1");
    client(&server).webhooks().deliveries().list(params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "ac_test_1"), ("webhook_id", "wh_test_1")]));
}

#[test]
fn secrets_do_not_show_in_debug() {
    let params = UpdateWebhookParams::new().endpoint("https://example.com/v2");
    let text = format!("{params:?}");
    assert!(text.contains("https://example.com/v2"), "{text}");
    let secret: webhooks::WebhookSecret =
        serde_json::from_value(json!({ "webhook_id": "wh_test_1", "secret": "whsec_raw_value" })).unwrap();
    let text = format!("{secret:?}");
    assert!(!text.contains("whsec_raw_value") && text.contains("[redacted]"), "{text}");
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
async fn secret_returns_the_raw_secret() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/webhooks/wh_test_1/secret"))
        .respond_with(ok(json!({ "webhook_id": "wh_test_1", "secret": "whsec_raw_value" })))
        .mount(&server)
        .await;

    let secret = client(&server).webhooks().secret("wh_test_1").await.unwrap();
    assert_eq!(secret.webhook_id, "wh_test_1");
    assert_eq!(secret.secret, "whsec_raw_value");
}

#[tokio::test]
async fn deliveries_list_reads_a_page() {
    let server = MockServer::start().await;
    let mut listed = delivery();
    listed.as_object_mut().unwrap().remove("delivery_attempts");
    listed.as_object_mut().unwrap().remove("webhook");
    Mock::given(method("GET"))
        .and(path("/v1/webhooks/deliveries"))
        .respond_with(page(vec![listed]))
        .mount(&server)
        .await;

    let deliveries = client(&server).webhooks().deliveries().list(Default::default()).await.unwrap();
    assert_eq!(deliveries.data[0].status, "FAILED");
    assert_eq!(deliveries.data[0].delivery_attempts, None);
    assert!(query(&only_request(&server).await).is_empty());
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
    assert_eq!(delivery.attempts, 2.0);
    assert_eq!(delivery.next_retry_at, None);
    let attempts = delivery.delivery_attempts.unwrap();
    assert_eq!(attempts[0].status, "FAILED");
    assert_eq!(attempts[0].response_code, Some(500.0));
    assert_eq!(attempts[1].response_body, None);
    assert_eq!(delivery.webhook.unwrap().id, "wh_test_1");
}

#[tokio::test]
async fn deliveries_retry_failed_posts_to_the_webhook() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/webhooks/wh_test_1/deliveries/retry-failed"))
        .respond_with(ok(json!({ "webhook_id": "wh_test_1", "queued": 12, "has_more": false })))
        .mount(&server)
        .await;

    let result = client(&server).webhooks().deliveries().retry_failed("wh_test_1").await.unwrap();
    assert_eq!(result.queued, 12);
    assert!(!result.has_more);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn retry_failed_on_a_disabled_webhook_is_a_conflict() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(failure(409, "invalid_request_error", "webhook_disabled", "Webhook is disabled"))
        .mount(&server)
        .await;

    let error = client(&server).webhooks().deliveries().retry_failed("wh_test_1").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(error.error_code(), Some("webhook_disabled"));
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
    assert_eq!(delivery.status, "PAUSED");
    assert_eq!(delivery.delivery_attempts.unwrap()[0].status, "SKIPPED");
}

#[tokio::test]
async fn a_failed_call_keeps_the_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(failure(404, "invalid_request_error", "resource_missing", "Webhook not found"))
        .mount(&server)
        .await;
    let error = client(&server).webhooks().retrieve("wh_missing").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(error.error_code(), Some("resource_missing"));
}

// ---------- signature verification ----------

const SECRET: &str = "whsec_test_secret";
const PAYLOAD: &str = r#"{"id":"ev_test_1","event":"payment.succeeded","metadata":{"accountId":"ac_test_1","subjectId":"pmt_test_1","subjectType":"payment"},"createdAt":"2026-06-13T09:10:40.232Z","sandboxMode":true,"data":{"object":{"object":"payment","id":"pmt_test_1","amount":"125000"}}}"#;
// printf '%s' "$PAYLOAD" | openssl dgst -sha256 -hmac 'whsec_test_secret'
const SIGNATURE: &str = "sha256=a9bfa3f6a4c8a8034607792ed0b996b9fc33d011aac3bbb7eba4d46bb47e1178";

fn hex_hmac(secret: &str, parts: &[&[u8]]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// A `t=<unix>,v1=<hex>` header for `body`, signed at `timestamp`.
pub fn timestamped(secret: &str, timestamp: u64, body: &str) -> String {
    format!("t={timestamp},v1={}", hex_hmac(secret, &[format!("{timestamp}.").as_bytes(), body.as_bytes()]))
}

fn verify(body: &str, header: Option<&str>, secrets: &[&str]) -> Result<(), Error> {
    webhooks::verify_signature(body.as_bytes(), header, secrets, None)
}

#[derive(Debug, Deserialize, PartialEq)]
struct PaymentData {
    object: PaymentObject,
}

#[derive(Debug, Deserialize, PartialEq)]
struct PaymentObject {
    id: String,
    amount: String,
}

#[test]
fn the_header_names_and_the_tolerance_match_the_api() {
    assert_eq!(SIGNATURE_HEADERS, ["Hsrcpay-Signature", "X-Hsrcpay-Signature"]);
    assert_eq!(DEFAULT_TOLERANCE, Duration::from_secs(300));
}

#[test]
fn a_timestamped_signature_verifies_and_builds_the_event() {
    let header = timestamped(SECRET, now(), PAYLOAD);
    verify(PAYLOAD, Some(&header), &[SECRET]).unwrap();

    let event: WebhookEvent = webhooks::construct_event(PAYLOAD.as_bytes(), Some(&header), &[SECRET], None).unwrap();
    assert_eq!(event.id, "ev_test_1");
    assert_eq!(event.data["object"]["amount"], "125000");
    assert_eq!(event.rest["event"], "payment.succeeded");
    assert_eq!(event.rest["metadata"]["subjectId"], "pmt_test_1");
    assert_eq!(event.rest["sandboxMode"], true);
}

#[test]
fn the_event_payload_can_be_typed() {
    let event: WebhookEvent<PaymentData> =
        webhooks::construct_event(PAYLOAD.as_bytes(), Some(SIGNATURE), &[SECRET], None).unwrap();
    assert_eq!(event.data.object, PaymentObject { id: "pmt_test_1".into(), amount: "125000".into() });
}

#[test]
fn a_hex_signature_of_the_body_verifies() {
    verify(PAYLOAD, Some(SIGNATURE), &[SECRET]).unwrap();
    verify(PAYLOAD, Some(&format!("  {SIGNATURE} ")), &[SECRET]).unwrap();
}

#[test]
fn any_of_several_secrets_verifies_during_a_rotation() {
    let header = timestamped("whsec_new", now(), PAYLOAD);
    verify(PAYLOAD, Some(&header), &["whsec_old", "whsec_new"]).unwrap();
    verify(PAYLOAD, Some(SIGNATURE), &["whsec_other", SECRET]).unwrap();
    assert!(verify(PAYLOAD, Some(&header), &["whsec_old"]).is_err());
}

#[test]
fn any_of_several_v1_signatures_verifies() {
    let timestamp = now();
    let good = hex_hmac(SECRET, &[format!("{timestamp}.").as_bytes(), PAYLOAD.as_bytes()]);
    let header = format!("t={timestamp},v1={},v1={good}", "0".repeat(64));
    verify(PAYLOAD, Some(&header), &[SECRET]).unwrap();
}

#[test]
fn an_old_or_future_timestamp_is_refused_unless_the_tolerance_allows_it() {
    for timestamp in [now() - 1000, now() + 1000] {
        let header = timestamped(SECRET, timestamp, PAYLOAD);
        let error = verify(PAYLOAD, Some(&header), &[SECRET]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WebhookSignature);
        let wide = Some(Duration::from_secs(3600));
        webhooks::verify_signature(PAYLOAD.as_bytes(), Some(&header), &[SECRET], wide).unwrap();
    }
}

#[test]
fn a_malformed_timestamp_is_refused() {
    let header = format!("t=yesterday,v1={}", "0".repeat(64));
    assert_eq!(verify(PAYLOAD, Some(&header), &[SECRET]).unwrap_err().kind(), ErrorKind::WebhookSignature);
}

#[test]
fn a_tampered_body_is_refused() {
    let tampered = PAYLOAD.replace("125000", "999999");
    let header = timestamped(SECRET, now(), PAYLOAD);
    for header in [header.as_str(), SIGNATURE] {
        let error = verify(&tampered, Some(header), &[SECRET]).unwrap_err();
        assert!(matches!(error, Error::WebhookSignature(_)));
        let error = webhooks::construct_event::<Value>(tampered.as_bytes(), Some(header), &[SECRET], None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WebhookSignature);
    }
}

#[test]
fn a_signature_made_for_another_timestamp_is_refused() {
    let timestamp = now();
    let signature = hex_hmac(SECRET, &[format!("{timestamp}.").as_bytes(), PAYLOAD.as_bytes()]);
    let header = format!("t={},v1={signature}", timestamp - 1);
    assert!(verify(PAYLOAD, Some(&header), &[SECRET]).is_err());
}

#[test]
fn a_wrong_secret_is_refused() {
    assert!(verify(PAYLOAD, Some(SIGNATURE), &["whsec_other"]).is_err());
}

#[test]
fn a_missing_or_empty_header_is_refused() {
    for header in [None, Some(""), Some("   ")] {
        let error = verify(PAYLOAD, header, &[SECRET]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WebhookSignature);
    }
    let error = webhooks::construct_event::<Value>(PAYLOAD.as_bytes(), None, &[SECRET], None).unwrap_err();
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
        format!("v1={digest}"),
    ] {
        assert!(verify(PAYLOAD, Some(&signature), &[SECRET]).is_err(), "{signature}");
    }
}

#[test]
fn a_missing_or_empty_secret_is_refused() {
    for secrets in [&[][..], &[""][..], &[SECRET, ""][..]] {
        let error = verify(PAYLOAD, Some(SIGNATURE), secrets).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WebhookSignature);
    }
}

#[test]
fn a_signed_body_that_is_not_an_event_is_a_decode_error() {
    // printf '%s' 'not json' | openssl dgst -sha256 -hmac 'whsec_test_secret'
    let signature = "sha256=2ee090c3bf98beb42b74f0d7922a5e887b41c9fef07205cbbd1a04b0116d61fe";
    let error = webhooks::construct_event::<Value>(b"not json", Some(signature), &[SECRET], None).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ResponseMismatch);
    assert!(matches!(error, Error::Decode(_)));

    // printf '%s' '{"id":"ev_1"}' | openssl dgst -sha256 -hmac 'whsec_test_secret'
    let signature = "sha256=672424934eda78ae830983705eced3bd4fbf2716db7a3da4ca7e42787907f309";
    let error = webhooks::construct_event::<Value>(br#"{"id":"ev_1"}"#, Some(signature), &[SECRET], None).unwrap_err();
    assert!(matches!(error, Error::Decode(_)), "an event needs `data`");
}
