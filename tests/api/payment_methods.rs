use hsrcpay::payment_methods::{
    AttachPaymentMethodParams, CreatePaymentMethodParams, CreatePaymentMethodParamsCrypto,
    CreatePaymentMethodParamsWallet, ListPaymentMethodsParams,
};
use hsrcpay::payments::{ConfirmPaymentParamsPaymentMethod1Data2Brand, CreatePaymentParamsPreferencesMethodKind};
use hsrcpay::transactions::{
    TransactionPaymentMethodDetails, TransactionPaymentMethodDetails1Brand, TransactionPaymentMethodDetails1Funding,
    TransactionPaymentMethodStatus, TransactionPaymentMethodUsage,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{assert_generated_idempotency_key, body, client, ok, only_request, page, pairs, query};

fn card_method() -> Value {
    json!({
        "object": "payment_method",
        "id": "pm_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "kind": "card",
        "method_key": "card:visa",
        "display_brand": "visa",
        "display_suffix": "4242",
        "status": "ACTIVE",
        "usage": "saved",
        "saved_from_id": "pm_test_once",
        "consumed_at": null,
        "country": "TR",
        "details": {
            "brand": "visa",
            "acceptance_networks": ["visa"],
            "funding": "credit",
            "issuer": "Example Bank",
            "iin": 424242,
            "exp_month": 12,
            "exp_year": 2030,
            "holder_name_masked": "A*** L***",
        },
        "fingerprint": "fp_1",
        "metadata": {},
        "deleted": false,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn wallet_method() -> Value {
    let mut method = card_method();
    method["kind"] = json!("wallet");
    method["method_key"] = json!("wallet:cash_app_pay");
    method["display_brand"] = json!("cash_app_pay");
    method["display_suffix"] = json!("ada");
    method["country"] = json!(null);
    method["details"] = json!({ "brand": "cash_app_pay", "masked_handle": "$a**a" });
    method["status"] = json!("CONSUMED");
    method["usage"] = json!("single_use");
    method["saved_from_id"] = json!(null);
    method["consumed_at"] = json!("2026-06-13T09:11:00.000Z");
    method["fingerprint"] = json!(null);
    method
}

fn crypto_method() -> Value {
    let mut method = card_method();
    method["kind"] = json!("crypto");
    method["method_key"] = json!("crypto:usdc@solana");
    method["display_brand"] = json!("usdc");
    method["details"] = json!({
        "asset": "usdc",
        "network": "solana",
        "payer_address": null,
        "refund_address": "So1Refund",
    });
    method
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-methods"))
        .respond_with(page(vec![card_method(), wallet_method(), crypto_method()]))
        .mount(&server)
        .await;

    let params = ListPaymentMethodsParams::new().customer_id("cus_test_1").account_id("acc_test_1");
    let methods = client(&server).payment_methods().list(params).await.unwrap();
    assert_eq!(methods.data.len(), 3);
    assert_eq!(methods.data[1].kind, CreatePaymentParamsPreferencesMethodKind::Wallet);
    assert_eq!(methods.data[1].status, TransactionPaymentMethodStatus::Consumed);
    assert_eq!(methods.data[1].usage, TransactionPaymentMethodUsage::SingleUse);
    assert_eq!(methods.data[1].consumed_at.as_deref(), Some("2026-06-13T09:11:00.000Z"));
    assert_eq!(methods.data[2].kind, CreatePaymentParamsPreferencesMethodKind::Crypto);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1"), ("customer_id", "cus_test_1")]));
}

#[tokio::test]
async fn retrieve_reads_card_details() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-methods/pm_test_1"))
        .respond_with(ok(card_method()))
        .mount(&server)
        .await;

    let method = client(&server).payment_methods().retrieve("pm_test_1").await.unwrap();
    assert_eq!(method.status, TransactionPaymentMethodStatus::Active);
    assert_eq!(method.display_suffix.as_deref(), Some("4242"));
    assert_eq!(method.usage, TransactionPaymentMethodUsage::Saved);
    assert_eq!(method.saved_from_id.as_deref(), Some("pm_test_once"));
    assert_eq!(method.fingerprint.as_deref(), Some("fp_1"));
    let TransactionPaymentMethodDetails::TransactionPaymentMethodDetails1(card) = method.details else {
        panic!("expected card details");
    };
    assert_eq!(card.brand, Some(TransactionPaymentMethodDetails1Brand::Visa));
    assert_eq!(card.funding, Some(TransactionPaymentMethodDetails1Funding::Credit));
    assert_eq!(card.exp_year, Some(2030));
    assert_eq!(card.iin, Some(424242));
}

#[tokio::test]
async fn create_sends_a_wallet() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payment-methods")).respond_with(ok(wallet_method())).mount(&server).await;

    let params = CreatePaymentMethodParams::Wallet(
        CreatePaymentMethodParamsWallet::new(ConfirmPaymentParamsPaymentMethod1Data2Brand::CashAppPay)
            .customer_id("cus_test_1")
            .cashtag("$ada"),
    );
    let method = client(&server).payment_methods().create(params).await.unwrap();
    let TransactionPaymentMethodDetails::TransactionPaymentMethodDetails2(wallet) = method.details else {
        panic!("expected wallet details");
    };
    assert_eq!(wallet.brand, ConfirmPaymentParamsPaymentMethod1Data2Brand::CashAppPay);
    assert_eq!(wallet.masked_handle.as_deref(), Some("$a**a"));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({ "kind": "wallet", "brand": "cash_app_pay", "customer_id": "cus_test_1", "cashtag": "$ada" })
    );
}

#[tokio::test]
async fn create_sends_a_crypto_method() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payment-methods")).respond_with(ok(crypto_method())).mount(&server).await;

    let params = CreatePaymentMethodParams::Crypto(
        CreatePaymentMethodParamsCrypto::new("usdc", "solana").account_id("acc_test_1").refund_address("So1Refund"),
    );
    let method = client(&server).payment_methods().create(params).await.unwrap();
    let TransactionPaymentMethodDetails::TransactionPaymentMethodDetails5(crypto) = method.details else {
        panic!("expected crypto details");
    };
    assert_eq!(crypto.network, "solana");
    assert_eq!(crypto.payer_address, None);

    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(
        body(&request),
        json!({
            "kind": "crypto",
            "asset": "usdc",
            "network": "solana",
            "account_id": "acc_test_1",
            "refund_address": "So1Refund",
        })
    );
}

#[tokio::test]
async fn attach_sends_the_customer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-methods/pm_test_1/attach"))
        .respond_with(ok(card_method()))
        .mount(&server)
        .await;

    let method = client(&server)
        .payment_methods()
        .attach("pm_test_1", AttachPaymentMethodParams::new("cus_test_1"))
        .await
        .unwrap();
    assert_eq!(method.customer_id.as_deref(), Some("cus_test_1"));
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "customer_id": "cus_test_1" }));
}

#[tokio::test]
async fn detach_posts_an_empty_object() {
    let server = MockServer::start().await;
    let mut detached = card_method();
    detached["customer_id"] = json!(null);
    Mock::given(method("POST"))
        .and(path("/v1/payment-methods/pm_test_1/detach"))
        .respond_with(ok(detached))
        .mount(&server)
        .await;

    let method = client(&server).payment_methods().detach("pm_test_1").await.unwrap();
    assert_eq!(method.customer_id, None);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({}));
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/payment-methods/pm_test_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "message": "success", "success": true })))
        .mount(&server)
        .await;

    client(&server).payment_methods().delete("pm_test_1").await.unwrap();
    only_request(&server).await;
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = card_method();
    newer["kind"] = json!("bnpl");
    newer["status"] = json!("SUSPENDED");
    newer["a_new_field"] = json!({ "nested": true });
    let mut new_network = card_method();
    new_network["details"]["brand"] = json!("rupay");
    new_network["details"]["acceptance_networks"] = json!(["rupay", "visa"]);
    new_network["details"]["tokenized"] = json!(true);
    Mock::given(method("GET")).respond_with(page(vec![newer, new_network])).mount(&server).await;

    let methods = client(&server).payment_methods().list(ListPaymentMethodsParams::new()).await.unwrap();
    assert_eq!(methods.data[0].kind, CreatePaymentParamsPreferencesMethodKind::Unknown("bnpl".into()));
    assert_eq!(methods.data[0].status, TransactionPaymentMethodStatus::Unknown("SUSPENDED".into()));
    let TransactionPaymentMethodDetails::TransactionPaymentMethodDetails1(card) = &methods.data[1].details else {
        panic!("expected card details");
    };
    assert_eq!(card.brand, Some(TransactionPaymentMethodDetails1Brand::Unknown("rupay".into())));
}
