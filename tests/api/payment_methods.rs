use hsrcpay::payment_methods::{
    AttachPaymentMethod, CardFunding, CardNetwork, CreateCryptoPaymentMethod, CreateWalletPaymentMethod,
    ListPaymentMethods, MethodKind, PaymentMethodDetails, PaymentMethodStatus, WalletBrand,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, ok, only_request, page, query};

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
        "is_guest": false,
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
        "save_preference": { "requested": true, "affected": true },
        "fingerprint": "fp_1",
        "second_fingerprint": null,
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
    method.as_object_mut().unwrap().remove("save_preference");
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
        .respond_with(page(vec![card_method(), wallet_method()]))
        .mount(&server)
        .await;

    let params = ListPaymentMethods::new().customer_id("cus_test_1").limit(10u32);
    let methods = client(&server).payment_methods().list(params).await.unwrap();
    assert_eq!(methods.data.len(), 2);
    assert_eq!(methods.data[1].kind, MethodKind::Wallet);
    assert_eq!(methods.data[1].save_preference, None);

    let expected = [("customer_id", "cus_test_1"), ("limit", "10")];
    assert_eq!(query(&only_request(&server).await), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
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
    assert_eq!(method.status, PaymentMethodStatus::Active);
    assert_eq!(method.display_suffix.as_deref(), Some("4242"));
    assert_eq!(method.second_fingerprint, None);
    assert_eq!(method.save_preference.as_ref().unwrap().requested, Some(true));
    let PaymentMethodDetails::Card(card) = method.typed_details() else {
        panic!("expected card details");
    };
    assert_eq!(card.brand, Some(CardNetwork::Visa));
    assert_eq!(card.funding, Some(CardFunding::Credit));
    assert_eq!(card.exp_year, Some(2030));
}

#[tokio::test]
async fn create_sends_a_wallet() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payment-methods")).respond_with(ok(wallet_method())).mount(&server).await;

    let params = CreateWalletPaymentMethod::new(WalletBrand::CashAppPay).customer_id("cus_test_1").cashtag("$ada");
    let method = client(&server).payment_methods().create(params).await.unwrap();
    let PaymentMethodDetails::Wallet(wallet) = method.typed_details() else {
        panic!("expected wallet details");
    };
    assert_eq!(wallet.brand, WalletBrand::CashAppPay);
    assert_eq!(wallet.masked_handle.as_deref(), Some("$a**a"));

    assert_eq!(
        body(&only_request(&server).await),
        json!({ "kind": "wallet", "brand": "cash_app_pay", "customer_id": "cus_test_1", "cashtag": "$ada" })
    );
}

#[tokio::test]
async fn create_sends_a_crypto_method() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payment-methods")).respond_with(ok(crypto_method())).mount(&server).await;

    let params = CreateCryptoPaymentMethod::new("usdc", "solana").account_id("acc_test_1").refund_address("So1Refund");
    let method = client(&server).payment_methods().create(params).await.unwrap();
    let PaymentMethodDetails::Crypto(crypto) = method.typed_details() else {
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

    let method =
        client(&server).payment_methods().attach("pm_test_1", AttachPaymentMethod::new("cus_test_1")).await.unwrap();
    assert_eq!(method.customer_id.as_deref(), Some("cus_test_1"));
    assert_eq!(body(&only_request(&server).await), json!({ "customer_id": "cus_test_1" }));
}

#[tokio::test]
async fn detach_posts_an_empty_body() {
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
    assert_eq!(body(&only_request(&server).await), json!({}));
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
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = card_method();
    newer["kind"] = json!("bnpl");
    newer["status"] = json!("SUSPENDED");
    newer["details"] = json!({ "provider": "klarna" });
    newer["a_new_field"] = json!({ "nested": true });
    let mut new_network = card_method();
    new_network["details"]["brand"] = json!("rupay");
    new_network["details"]["acceptance_networks"] = json!(["rupay", "visa"]);
    new_network["details"]["tokenized"] = json!(true);
    Mock::given(method("GET")).respond_with(page(vec![newer, new_network])).mount(&server).await;

    let methods = client(&server).payment_methods().list(ListPaymentMethods::new()).await.unwrap();
    assert_eq!(methods.data[0].kind, MethodKind::Unknown("bnpl".into()));
    assert_eq!(methods.data[0].status, PaymentMethodStatus::Unknown("SUSPENDED".into()));
    assert_eq!(methods.data[0].typed_details(), PaymentMethodDetails::Other(json!({ "provider": "klarna" })));
    let PaymentMethodDetails::Card(card) = methods.data[1].typed_details() else {
        panic!("expected card details");
    };
    assert_eq!(card.brand, Some(CardNetwork::Unknown("rupay".into())));
}
