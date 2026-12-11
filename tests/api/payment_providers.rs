use hsrcpay::payment_providers::{
    ListPaymentProviders, MethodKind, ProviderCountries, ProviderEnvironment, RetrievePaymentProvider,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, page, query};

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
    })
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn list_sends_the_filters_and_a_false_sandbox_mode() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-providers"))
        .respond_with(page(vec![provider()]))
        .mount(&server)
        .await;

    let params = ListPaymentProviders::new()
        .sandbox_mode(false)
        .method_kind(MethodKind::Card)
        .country("TR")
        .query("stri")
        .page(1u32);
    let providers = client(&server).payment_providers().list(params).await.unwrap();
    let stripe = &providers.data[0];
    assert!(stripe.countries.is_global());
    assert_eq!(stripe.method_kinds, vec![MethodKind::Card, MethodKind::Wallet]);
    assert_eq!(stripe.environments[1], ProviderEnvironment::Sandbox);
    assert!(stripe.credentials_fields[0].secret);
    assert_eq!(stripe.credentials_fields[0].help_text, None);
    assert_eq!(stripe.credentials_fields[0].order, Some(1.5));
    assert_eq!(stripe.options_schema, None);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("country", "TR"),
            ("method_kind", "card"),
            ("page", "1"),
            ("query", "stri"),
            ("sandbox_mode", "false"),
        ])
    );
}

#[tokio::test]
async fn retrieve_reads_one_provider() {
    let server = MockServer::start().await;
    let mut local = provider();
    local["countries"] = json!(["TR"]);
    Mock::given(method("GET")).and(path("/v1/payment-providers/iyzico")).respond_with(ok(local)).mount(&server).await;

    let provider = client(&server).payment_providers().retrieve("iyzico").await.unwrap();
    assert_eq!(provider.countries, ProviderCountries::Countries(vec!["TR".into()]));
    assert!(!provider.countries.is_global());
    assert_eq!(provider.capabilities[0]["minAmountMinor"], "50");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_sends_the_mode() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-providers/stripe"))
        .respond_with(ok(provider()))
        .mount(&server)
        .await;

    client(&server)
        .payment_providers()
        .retrieve_with("stripe", RetrievePaymentProvider::new().account_id("ac_test_1"))
        .await
        .unwrap();
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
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

    let provider = client(&server).payment_providers().retrieve("stripe").await.unwrap();
    assert_eq!(provider.method_kinds, vec![MethodKind::Unknown("bnpl".into())]);
    assert_eq!(provider.environments, vec![ProviderEnvironment::Unknown("staging".into())]);
}
