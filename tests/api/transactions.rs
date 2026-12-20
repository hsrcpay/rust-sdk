use hsrcpay::Currency;
use hsrcpay::payments::{CreatePaymentParamsPreferencesMethodKind, PaymentStatus};
use hsrcpay::transactions::{
    TransactionPaymentMethodDetails, TransactionPaymentMethodStatus, TransactionPaymentMethodUsage,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, query};

fn transaction() -> Value {
    json!({
        "payment": {
            "object": "payment",
            "id": "pmt_test_1",
            "account_id": "acc_test_1",
            "customer_id": "cus_test_1",
            "amount": 2500,
            "currency": "USD",
            "status": "SUCCEEDED",
            "metadata": {},
            "created_at": "2026-06-13T09:09:18.120Z",
            "updated_at": "2026-06-13T09:10:40.232Z",
            "checkout_session_id": null,
            "installments": null,
            "routing_origin": "AUTOPILOT",
        },
        "payment_methods": [{
            "object": "payment_method", "id": "pm_test_1", "account_id": "acc_test_1", "customer_id": "cus_test_1",
            "kind": "card", "method_key": "card:visa", "display_brand": "visa", "display_suffix": "4242",
            "status": "CONSUMED", "usage": "single_use", "country": "US",
            "details": { "brand": "visa", "acceptance_networks": ["visa"], "exp_month": 12, "exp_year": 2030 },
            "metadata": {}, "deleted": false,
            "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
        }],
        "payment_provider_configs": [{
            "object": "payment_provider_config", "id": "ppc_test_1", "account_id": "acc_test_1",
            "name": "Stripe US", "provider_identifier": "stripe", "status": "ACTIVE", "deleted": false,
            "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
        }],
        "payment_providers": [{ "object": "payment_provider", "identifier": "stripe", "name": "Stripe" }],
    })
}

#[tokio::test]
async fn retrieve_reads_the_context_of_a_payment() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/transactions/pmt_test_1"))
        .respond_with(ok(transaction()))
        .mount(&server)
        .await;

    let transaction = client(&server).transactions().retrieve("pmt_test_1").await.unwrap();
    assert_eq!(transaction.payment.status, PaymentStatus::Succeeded);
    assert_eq!(transaction.payment.currency, Currency::Usd);
    assert_eq!(transaction.payment.routing_origin.as_deref(), Some("AUTOPILOT"));
    let method = &transaction.payment_methods[0];
    assert_eq!(method.kind, CreatePaymentParamsPreferencesMethodKind::Card);
    assert_eq!(method.status, TransactionPaymentMethodStatus::Consumed);
    assert_eq!(method.usage, TransactionPaymentMethodUsage::SingleUse);
    assert_eq!(method.display_suffix.as_deref(), Some("4242"));
    let TransactionPaymentMethodDetails::TransactionPaymentMethodDetails1(card) = &method.details else {
        panic!("expected card details");
    };
    assert_eq!(card.exp_month, Some(12));
    assert_eq!(transaction.payment_provider_configs[0].name, "Stripe US");
    assert!(!transaction.payment_provider_configs[0].deleted);
    assert_eq!(transaction.payment_providers[0].identifier, "stripe");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = transaction();
    newer["payment"]["status"] = json!("ON_HOLD");
    newer["payment_providers"][0]["logo"] = json!("https://cdn/logo.png");
    newer["disputes"] = json!([]);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let transaction = client(&server).transactions().retrieve("pmt_test_1").await.unwrap();
    assert_eq!(transaction.payment.status, PaymentStatus::Unknown("ON_HOLD".into()));
    assert_eq!(transaction.payment_providers[0].name, "Stripe");
}
