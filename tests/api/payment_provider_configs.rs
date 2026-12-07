use hsrcpay::Currency;
use hsrcpay::payment_provider_configs::{
    CardOrigin, CreateFeeRule, CreatePaymentProviderConfig, GetConfigRouting, ListPaymentProviderConfigs,
    PaymentProviderConfigStatus, ProviderCredentials, UpdateFeeRule, UpdatePaymentProviderConfig,
};
use hsrcpay::payment_providers::MethodKind;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, created, ok, only_request, page, query};

fn fee_rule() -> Value {
    json!({
        "object": "payment_provider_config_fee_rule",
        "id": "pfr_1",
        "payment_provider_config_id": "ppc_1",
        "method_key": "card:visa",
        "installments": null,
        "card_origin": "domestic",
        "currency": null,
        "percent_bps": 290,
        "fixed_minor": "25",
        "fixed_currency": "TRY",
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn fee_rule_read() -> Value {
    let mut rule = fee_rule();
    let fields = rule.as_object_mut().unwrap();
    fields.insert("method_label".into(), json!("Visa"));
    fields.insert("method_kind".into(), json!("card"));
    fields.insert("installments_label".into(), json!("Single payment"));
    fields.insert("percent".into(), json!("2.90"));
    rule
}

fn config() -> Value {
    json!({
        "object": "payment_provider_config",
        "id": "ppc_1",
        "account_id": "ac_live_1",
        "name": "Stripe main",
        "provider_identifier": "stripe",
        "status": "active",
        "webhook_url": null,
        "credentials": {
            "secret_key": { "secret": true, "set": true, "hint": "…abcd" },
            "account": "acct_1",
        },
        "options": { "statement_descriptor": "ACME" },
        "allowed_capabilities": [{ "method": "card:visa", "minAmountMinor": "50" }],
        "definition_hash_at_write": "h_1",
        "definition_issues": [{ "path": "options.foo", "code": "unknown_field", "message": "Unknown field" }],
        "metadata": {},
        "deleted": false,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "fee_rules": [fee_rule()],
    })
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn list_sends_the_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs"))
        .respond_with(page(vec![config()]))
        .mount(&server)
        .await;

    let configs = client(&server)
        .payment_provider_configs()
        .list(ListPaymentProviderConfigs::new().page(2u32).limit(5u32))
        .await
        .unwrap();
    let config = &configs.data[0];
    assert_eq!(config.status, PaymentProviderConfigStatus::Active);
    assert_eq!(config.webhook_url, None);
    assert_eq!(config.credentials["secret_key"]["set"], true);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("limit", "5"), ("page", "2")]));
}

#[tokio::test]
async fn create_sends_the_account_in_the_query_and_masks_credentials_in_debug() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-provider-configs"))
        .respond_with(created(config()))
        .mount(&server)
        .await;

    let credentials = ProviderCredentials::new().insert("secret_key", "sk_live_topsecret");
    let params = CreatePaymentProviderConfig::new("stripe", credentials, vec![json!({ "method": "card:visa" })])
        .name("Stripe main");
    let debug = format!("{params:?}");
    assert!(!debug.contains("topsecret"), "{debug}");
    assert!(debug.contains("secret_key"), "{debug}");

    let config = client(&server).payment_provider_configs().create("ac_live_1", params).await.unwrap();
    assert_eq!(config.definition_issues[0].code, "unknown_field");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_live_1")]));
    assert_eq!(
        body(&request),
        json!({
            "provider_identifier": "stripe",
            "credentials": { "secret_key": "sk_live_topsecret" },
            "allowed_capabilities": [{ "method": "card:visa" }],
            "name": "Stripe main",
        })
    );
}

#[tokio::test]
async fn retrieve_reads_the_fee_rules() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs/ppc_1"))
        .respond_with(ok(config()))
        .mount(&server)
        .await;

    let config = client(&server).payment_provider_configs().retrieve("ppc_1").await.unwrap();
    let rule = &config.fee_rules.unwrap()[0];
    assert_eq!(rule.fixed_minor, 25);
    assert_eq!(rule.card_origin, Some(CardOrigin::Domestic));
    assert_eq!(rule.currency, None);
    assert_eq!(rule.method_label, None);
    assert_eq!(config.options["statement_descriptor"], "ACME");
}

#[tokio::test]
async fn update_sends_a_put_with_the_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/payment-provider-configs/ppc_1"))
        .respond_with(ok(config()))
        .mount(&server)
        .await;

    let params = UpdatePaymentProviderConfig::new()
        .status(PaymentProviderConfigStatus::Disabled)
        .credentials(ProviderCredentials::new().insert("secret_key", "sk_live_rotated"));
    assert!(!format!("{params:?}").contains("rotated"));
    client(&server).payment_provider_configs().update("ppc_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "status": "disabled", "credentials": { "secret_key": "sk_live_rotated" } }));
}

#[tokio::test]
async fn delete_returns_true() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/payment-provider-configs/ppc_1"))
        .respond_with(ok(json!(true)))
        .mount(&server)
        .await;

    let deleted = client(&server).payment_provider_configs().delete("ppc_1").await.unwrap();
    assert!(deleted);
}

#[tokio::test]
async fn routing_reads_the_references() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs/ppc_1/routing"))
        .respond_with(ok(json!({
            "config_id": "ppc_1",
            "policy": { "id": "rp_1", "version": 3 },
            "referenced": true,
            "references": [{
                "policy_id": "rp_1", "policy_version": 3, "rule_id": "rr_1",
                "priority": 1, "position": 2, "strategy": "ordered",
            }],
        })))
        .mount(&server)
        .await;

    let routing = client(&server).payment_provider_configs().routing("ppc_1").await.unwrap();
    assert!(routing.referenced);
    assert_eq!(routing.policy.unwrap().version, 3);
    assert_eq!(routing.references[0].position, 2);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn routing_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs/ppc_1/routing"))
        .respond_with(ok(json!({
            "config_id": "ppc_1", "policy": null, "referenced": false, "references": [],
        })))
        .mount(&server)
        .await;

    let routing = client(&server)
        .payment_provider_configs()
        .routing_with("ppc_1", GetConfigRouting::new().account_id("ac_live_1"))
        .await
        .unwrap();
    assert_eq!(routing.policy, None);
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_live_1")]));
}

#[tokio::test]
async fn fee_rules_list_returns_a_plain_list_with_labels() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules"))
        .respond_with(ok(json!([fee_rule_read()])))
        .mount(&server)
        .await;

    let rules = client(&server).payment_provider_configs().fee_rules().list("ppc_1").await.unwrap();
    assert_eq!(rules[0].method_kind, Some(MethodKind::Card));
    assert_eq!(rules[0].percent.as_deref(), Some("2.90"));
    assert_eq!(rules[0].installments, None);
}

#[tokio::test]
async fn fee_rules_create_sends_the_rule() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules"))
        .respond_with(created(fee_rule_read()))
        .mount(&server)
        .await;

    let params =
        CreateFeeRule::new(290u32, 25i64, Currency::Try).method_key("card:visa").card_origin(CardOrigin::Domestic);
    let rule = client(&server).payment_provider_configs().fee_rules().create("ppc_1", params).await.unwrap();
    assert_eq!(rule.id, "pfr_1");

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({
            "percent_bps": 290, "fixed_minor": 25, "fixed_currency": "TRY",
            "method_key": "card:visa", "card_origin": "domestic",
        })
    );
}

#[tokio::test]
async fn fee_rules_update_can_clear_a_match_field() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules/pfr_1"))
        .respond_with(ok(fee_rule_read()))
        .mount(&server)
        .await;

    let params = UpdateFeeRule::new().card_origin(None).percent_bps(310u32);
    client(&server).payment_provider_configs().fee_rules().update("ppc_1", "pfr_1", params).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "card_origin": null, "percent_bps": 310 }));
}

#[tokio::test]
async fn fee_rules_delete_returns_true() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules/pfr_1"))
        .respond_with(ok(json!(true)))
        .mount(&server)
        .await;

    let deleted = client(&server).payment_provider_configs().fee_rules().delete("ppc_1", "pfr_1").await.unwrap();
    assert!(deleted);
}

#[tokio::test]
async fn fee_rules_options_reads_the_picker_data() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules/options"))
        .respond_with(ok(json!({
            "object": "payment_provider_config_fee_rule_options",
            "methods": [{
                "method_key": "card:visa", "label": "Visa", "kind": "card",
                "supports_installments": true, "installment_counts": [2, 3, 6],
                "card_origin_applicable": true,
            }],
            "supports_installments": true,
            "card_origins": ["domestic", "international"],
            "currencies": ["TRY", "USD"],
            "percent_bps": { "min": 0, "max": 10000 },
        })))
        .mount(&server)
        .await;

    let options = client(&server).payment_provider_configs().fee_rules().options("ppc_1").await.unwrap();
    assert_eq!(options.methods[0].installment_counts, vec![2, 3, 6]);
    assert_eq!(options.card_origins[1], CardOrigin::International);
    assert_eq!(options.percent_bps.max, 10000);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = config();
    newer["status"] = json!("suspended");
    newer["fee_rules"][0]["card_origin"] = json!("regional");
    newer["fee_rules"][0]["fixed_minor"] = json!(40);
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let config = client(&server).payment_provider_configs().retrieve("ppc_1").await.unwrap();
    assert_eq!(config.status, PaymentProviderConfigStatus::Unknown("suspended".into()));
    let rule = &config.fee_rules.unwrap()[0];
    assert_eq!(rule.card_origin, Some(CardOrigin::Unknown("regional".into())));
    assert_eq!(rule.fixed_minor, 40);
    assert_eq!(serde_json::to_value(rule).unwrap()["fixed_minor"], "40");
}
