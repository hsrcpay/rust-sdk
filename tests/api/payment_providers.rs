use hsrcpay::payment_providers::{
    ListPaymentProvidersParams, PaymentProviderBrowserWindow, PaymentProviderCountries, RetrievePaymentProviderParams,
    RetrievePaymentProviderParamsSandboxMode,
};
use hsrcpay::payments::CreatePaymentParamsPreferencesMethodKind;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, page, pairs, query};

fn provider() -> Value {
    json!({
        "object": "payment_provider",
        "identifier": "stripe",
        "name": "Stripe",
        "family": "stripe",
        "countries": "global",
        "environments": ["production", "sandbox"],
        "definition_hash": "h_1",
        "credentials_fields": [{
            "key": "secret_key",
            "label": "Secret key",
            "secret": true,
            "required": true,
            "help_text": null,
            "placeholder": "sk_live_...",
            "order": 1.5,
        }],
        "options_fields": [],
        "credentials_schema": { "type": "object" },
        "options_schema": null,
        "ingest": { "kind": "webhook" },
        "method_kinds": ["card", "wallet"],
        "method_keys": ["card:visa", "wallet:apple_pay"],
        "capabilities": [{ "method": "card:visa", "minAmountMinor": "50" }],
        "suggested_allowed_capabilities": [{ "method": "card:visa" }],
        "browser": null,
    })
}

#[tokio::test]
async fn list_sends_the_filters_and_a_false_sandbox_mode() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-providers"))
        .respond_with(page(vec![provider()]))
        .mount(&server)
        .await;

    let params = ListPaymentProvidersParams::new()
        .sandbox_mode(RetrievePaymentProviderParamsSandboxMode::False)
        .method_kind(CreatePaymentParamsPreferencesMethodKind::Card)
        .country("TR")
        .query("stri");
    let providers = client(&server).payment_providers().list(params).await.unwrap();
    let stripe = &providers.data[0];
    assert_eq!(stripe.countries, PaymentProviderCountries::Variant("global".into()));
    assert_eq!(stripe.method_kinds, ["card", "wallet"]);
    assert_eq!(stripe.environments[1], "sandbox");
    assert!(stripe.credentials_fields[0].secret);
    assert_eq!(stripe.credentials_fields[0].help_text, None);
    assert_eq!(stripe.credentials_fields[0].order, Some(1.5));
    assert_eq!(stripe.options_schema, None);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[("country", "TR"), ("method_kind", "card"), ("query", "stri"), ("sandbox_mode", "false")])
    );
}

#[tokio::test]
async fn retrieve_reads_one_provider() {
    let server = MockServer::start().await;
    let mut local = provider();
    local["countries"] = json!(["TR"]);
    Mock::given(method("GET")).and(path("/v1/payment-providers/iyzico")).respond_with(ok(local)).mount(&server).await;

    let provider =
        client(&server).payment_providers().retrieve("iyzico", RetrievePaymentProviderParams::new()).await.unwrap();
    assert_eq!(provider.countries, PaymentProviderCountries::List(vec!["TR".into()]));
    assert_eq!(provider.capabilities[0]["minAmountMinor"], "50");
    assert_eq!(provider.browser, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_reads_the_browser_flow() {
    let server = MockServer::start().await;
    let mut browser = provider();
    browser["browser"] = json!({ "driver": "stripe", "public_key_field": "publishable_key", "window": "inline" });
    Mock::given(method("GET")).respond_with(ok(browser)).mount(&server).await;

    let provider =
        client(&server).payment_providers().retrieve("stripe", RetrievePaymentProviderParams::new()).await.unwrap();
    let browser = provider.browser.unwrap();
    assert_eq!(browser.driver, "stripe");
    assert_eq!(browser.public_key_field.as_deref(), Some("publishable_key"));
    assert_eq!(browser.window, PaymentProviderBrowserWindow::Inline);
}

#[tokio::test]
async fn retrieve_sends_the_account_and_the_mode() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-providers/stripe"))
        .respond_with(ok(provider()))
        .mount(&server)
        .await;

    let params = RetrievePaymentProviderParams::new()
        .account_id("ac_test_1")
        .sandbox_mode(RetrievePaymentProviderParamsSandboxMode::True);
    client(&server).payment_providers().retrieve("stripe", params).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1"), ("sandbox_mode", "true")]));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = provider();
    newer["method_kinds"] = json!(["bnpl"]);
    newer["environments"] = json!(["staging"]);
    newer["a_new_field"] = json!({ "nested": true });
    newer["credentials_fields"][0]["new"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let provider =
        client(&server).payment_providers().retrieve("stripe", RetrievePaymentProviderParams::new()).await.unwrap();
    assert_eq!(provider.method_kinds, ["bnpl"]);
    assert_eq!(provider.environments, ["staging"]);
}
