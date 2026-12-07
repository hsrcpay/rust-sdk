use hsrcpay::Currency;
use hsrcpay::refunds::{ListRefunds, RefundReason};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, page, query};

fn refund() -> Value {
    json!({
        "object": "refund",
        "id": "re_test_1",
        "charge_id": "ch_test_1",
        "status": "SUCCEEDED",
        "reason": "CUSTOMER_REQUEST",
        "reason_other": null,
        "metadata": { "order_id": "o1" },
        "amount": 2500,
        "currency": "TRY",
        "destination": null,
        "asset_amount": null,
        "rate": null,
        "provider_quote_id": null,
        "overpay_return": false,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

#[tokio::test]
async fn retrieve_reads_one_refund() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/refunds/re_test_1")).respond_with(ok(refund())).mount(&server).await;

    let refund = client(&server).refunds().retrieve("re_test_1").await.unwrap();
    assert_eq!(refund.id, "re_test_1");
    assert_eq!(refund.amount, 2500);
    assert_eq!(refund.currency, Currency::Try);
    assert_eq!(refund.reason, RefundReason::CustomerRequest);
    assert_eq!(refund.destination, None);
    assert_eq!(refund.metadata["order_id"], "o1");
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/refunds")).respond_with(page(vec![refund()])).mount(&server).await;

    let params = ListRefunds::new().payment_id("pmt_test_1").page(2u32).limit(50u32);
    let refunds = client(&server).refunds().list(params).await.unwrap();
    assert_eq!(refunds.data.len(), 1);
    assert_eq!(refunds.total, 1);

    let request = only_request(&server).await;
    let expected = [("limit", "50"), ("page", "2"), ("payment_id", "pmt_test_1")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = refund();
    newer["reason"] = json!("GOODWILL");
    newer["currency"] = json!("JPY");
    newer["a_new_field"] = json!({ "nested": true });
    newer["destination"] = json!({ "address": "addr", "network": "solana", "asset": "usdc", "new": 1 });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let refund = client(&server).refunds().retrieve("re_test_1").await.unwrap();
    assert_eq!(refund.reason, RefundReason::Unknown("GOODWILL".into()));
    assert_eq!(refund.currency.as_str(), "JPY");
    assert_eq!(refund.destination.unwrap().network, "solana");
}
