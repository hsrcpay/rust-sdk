use hsrcpay::Currency;
use hsrcpay::charges::ListChargesParamsOrderBy;
use hsrcpay::payments::{ListPaymentsParamsOrderDirection, ListPaymentsParamsStatus};
use hsrcpay::refunds::{ListRefundsParams, RetrieveRefundParams};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, header, idempotency_key, ok, only_request, page, pairs, query};

fn refund() -> Value {
    json!({
        "object": "refund",
        "id": "re_test_1",
        "charge_id": "ch_test_1",
        "payment_id": "pmt_test_1",
        "target": "original",
        "wallet_id": null,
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

    let refund = client(&server).refunds().retrieve("re_test_1", RetrieveRefundParams::new()).await.unwrap();
    assert_eq!(refund.id, "re_test_1");
    assert_eq!(refund.amount, 2500.0);
    assert_eq!(refund.currency, Currency::Try);
    assert_eq!(refund.reason, "CUSTOMER_REQUEST");
    assert_eq!(refund.destination, None);
    assert_eq!(refund.payment, None);
    assert_eq!(refund.metadata["order_id"], "o1");

    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(header(&request, "hsrcpay-version").as_deref(), Some("2026-12-19"));
    assert_eq!(idempotency_key(&request), None);
}

#[tokio::test]
async fn retrieve_can_include_the_payment() {
    let server = MockServer::start().await;
    let mut body = refund();
    body["payment"] = json!({
        "id": "pmt_test_1", "charge_id": "ch_test_1", "amount": 2500, "currency": "TRY",
        "created_at": "2026-06-13T09:09:18.120Z", "customer_id": "cus_1", "customer_label": "Ada",
        "provider_identifier": "stripe", "method_key": "card:visa", "method_brand": "visa", "method_suffix": "4242",
    });
    Mock::given(method("GET")).and(path("/v1/refunds/re_test_1")).respond_with(ok(body)).mount(&server).await;

    let refund = client(&server)
        .refunds()
        .retrieve("re_test_1", RetrieveRefundParams::new().include_payment(true))
        .await
        .unwrap();
    let payment = refund.payment.unwrap();
    assert_eq!(payment.id, "pmt_test_1");
    assert_eq!(payment.method_suffix.as_deref(), Some("4242"));
    assert_eq!(query(&only_request(&server).await), pairs(&[("include_payment", "true")]));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/refunds")).respond_with(page(vec![refund()])).mount(&server).await;

    let params = ListRefundsParams::new()
        .payment_id("pmt_test_1")
        .status(ListPaymentsParamsStatus::List(vec!["SUCCEEDED".into(), "PENDING".into()]))
        .currency(Currency::Try)
        .order_by(ListChargesParamsOrderBy::Amount)
        .order_direction(ListPaymentsParamsOrderDirection::Asc)
        .include_payment(false);
    let refunds = client(&server).refunds().list(params).await.unwrap();
    assert_eq!(refunds.data.len(), 1);
    assert_eq!(refunds.total, 1);
    assert!(!refunds.has_next());

    let request = only_request(&server).await;
    let expected = pairs(&[
        ("currency", "TRY"),
        ("include_payment", "false"),
        ("order_by", "amount"),
        ("order_direction", "asc"),
        ("payment_id", "pmt_test_1"),
        ("status", "PENDING"),
        ("status", "SUCCEEDED"),
    ]);
    assert_eq!(query(&request), expected);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = refund();
    newer["reason"] = json!("GOODWILL");
    newer["currency"] = json!("XAU");
    newer["a_new_field"] = json!({ "nested": true });
    newer["destination"] = json!({ "address": "addr", "network": "solana", "asset": "usdc", "new": 1 });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let refund = client(&server).refunds().retrieve("re_test_1", RetrieveRefundParams::new()).await.unwrap();
    assert_eq!(refund.reason, "GOODWILL");
    assert_eq!(refund.currency, Currency::Unknown("XAU".into()));
    assert_eq!(refund.destination.unwrap().network, "solana");
}
