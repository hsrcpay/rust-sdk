use std::collections::BTreeMap;

use hsrcpay::payment_provider_configs::{
    CreatePaymentProviderConfigFeeRuleParams, CreatePaymentProviderConfigFeeRuleParamsFixedMinor,
    CreatePaymentProviderConfigParams, ListPaymentProviderConfigsParams,
    PaymentProviderConfigRoutingReferenceTargetKind, PaymentProviderConfigStatus, RoutingPaymentProviderConfigParams,
    UpdatePaymentProviderConfigFeeRuleParams, UpdatePaymentProviderConfigParams,
};
use hsrcpay::payments::{CreatePaymentParamsPreferencesMethodKind, PaymentProviderConfigFeeRuleCardOrigin};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
    requests,
};

fn map(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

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
        "health": {
            "condition": "working",
            "restricted_operations": [],
            "findings": [],
            "webhook": { "setup": "api", "state": "working", "last_notification_at": null },
            "provider_account_id": "acct_1",
            "account_mode": "test",
            "last_checked_at": null,
            "last_passed_at": null,
            "locked_credential_fields": [],
        },
        "metadata": {},
        "deleted": false,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "fee_rules": [fee_rule()],
    })
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    let mut with_stats = config();
    with_stats["stats"] = json!({ "success_rate": 0.98, "p50_latency_ms": 420, "finished_24h": 50, "timeouts_1h": 0 });
    Mock::given(method("GET"))
        .and(path("/v1/payment-provider-configs"))
        .respond_with(page(vec![with_stats]))
        .mount(&server)
        .await;

    let params = ListPaymentProviderConfigsParams::new().account_id("ac_live_1").include_stats(true);
    let configs = client(&server).payment_provider_configs().list(params).await.unwrap();
    let config = &configs.data[0];
    assert_eq!(config.status, PaymentProviderConfigStatus::Active);
    assert_eq!(config.webhook_url, None);
    assert_eq!(config.credentials["secret_key"]["set"], true);
    assert_eq!(config.stats.as_ref().unwrap().success_rate, Some(0.98));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_live_1"), ("include_stats", "true")]));
}

#[tokio::test]
async fn create_sends_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-provider-configs"))
        .respond_with(created(config()))
        .mount(&server)
        .await;

    let params = CreatePaymentProviderConfigParams::new(
        "ac_live_1",
        "stripe",
        map(json!({ "secret_key": "sk_live_topsecret" })),
        vec![map(json!({ "method": "card:visa" }))],
    )
    .name("Stripe main");
    let config = client(&server).payment_provider_configs().create(params).await.unwrap();
    assert_eq!(config.definition_issues[0].code, "unknown_field");
    assert_eq!(config.definition_issues[0].path, "options.foo");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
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
    assert_eq!(rule.fixed_minor, "25");
    assert_eq!(rule.percent_bps, 290.0);
    assert_eq!(rule.card_origin, Some(PaymentProviderConfigFeeRuleCardOrigin::Domestic));
    assert_eq!(rule.currency, None);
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

    let params = UpdatePaymentProviderConfigParams::new()
        .status(PaymentProviderConfigStatus::Disabled)
        .credentials(map(json!({ "secret_key": "sk_live_rotated" })));
    client(&server).payment_provider_configs().update("ppc_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(body(&request), json!({ "status": "disabled", "credentials": { "secret_key": "sk_live_rotated" } }));
}

#[tokio::test]
async fn update_is_retried_because_a_put_is_safe_to_repeat() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(502)).up_to_n_times(1).mount(&server).await;
    Mock::given(method("PUT")).respond_with(ok(config())).mount(&server).await;

    let params = UpdatePaymentProviderConfigParams::new().name("Stripe EU");
    client(&server).payment_provider_configs().update("ppc_1", params).await.unwrap();
    assert_eq!(requests(&server).await.len(), 2);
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
                "rule_id": "rr_1", "rule_name": "TR cards", "step_id": "st_1", "step_position": 2,
                "target_kind": "config",
            }],
        })))
        .mount(&server)
        .await;

    let routing = client(&server)
        .payment_provider_configs()
        .routing("ppc_1", RoutingPaymentProviderConfigParams::new())
        .await
        .unwrap();
    assert!(routing.referenced);
    assert_eq!(routing.policy.unwrap().version, 3);
    assert_eq!(routing.references[0].step_position, 2);
    assert_eq!(routing.references[0].target_kind, PaymentProviderConfigRoutingReferenceTargetKind::Config);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn routing_sends_the_account() {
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
        .routing("ppc_1", RoutingPaymentProviderConfigParams::new().account_id("ac_live_1"))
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
    assert_eq!(rules[0].method_kind, Some(CreatePaymentParamsPreferencesMethodKind::Card));
    assert_eq!(rules[0].method_label, "Visa");
    assert_eq!(rules[0].percent, "2.90");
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

    let params = CreatePaymentProviderConfigFeeRuleParams::new(
        290,
        CreatePaymentProviderConfigFeeRuleParamsFixedMinor::String("25".into()),
        "TRY",
    )
    .method_key(Some("card:visa".into()))
    .card_origin(Some(PaymentProviderConfigFeeRuleCardOrigin::Domestic));
    let rule = client(&server).payment_provider_configs().fee_rules().create("ppc_1", params).await.unwrap();
    assert_eq!(rule.id, "pfr_1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    let sent = body(&request);
    assert_eq!(sent["percent_bps"].as_f64(), Some(290.0));
    assert_eq!(sent["fixed_minor"], "25");
    assert_eq!(sent["fixed_currency"], "TRY");
    assert_eq!(sent["method_key"], "card:visa");
    assert_eq!(sent["card_origin"], "domestic");
    assert_eq!(sent.as_object().unwrap().len(), 5);
}

#[tokio::test]
async fn fee_rules_update_can_clear_a_match_field() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/payment-provider-configs/ppc_1/fee-rules/pfr_1"))
        .respond_with(ok(fee_rule_read()))
        .mount(&server)
        .await;

    let params = UpdatePaymentProviderConfigFeeRuleParams::new().card_origin(None).percent_bps(310);
    client(&server).payment_provider_configs().fee_rules().update("ppc_1", "pfr_1", params).await.unwrap();
    let request = only_request(&server).await;
    let sent = body(&request);
    assert_eq!(sent["card_origin"], Value::Null);
    assert_eq!(sent["percent_bps"].as_f64(), Some(310.0));
    assert_eq!(sent.as_object().unwrap().len(), 2);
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
    assert_eq!(options.methods[0].installment_counts, vec![2.0, 3.0, 6.0]);
    assert_eq!(options.card_origins[1], PaymentProviderConfigFeeRuleCardOrigin::International);
    assert_eq!(options.percent_bps.max, 10000.0);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = config();
    newer["status"] = json!("suspended");
    newer["fee_rules"][0]["card_origin"] = json!("regional");
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let config = client(&server).payment_provider_configs().retrieve("ppc_1").await.unwrap();
    assert_eq!(config.status, PaymentProviderConfigStatus::Unknown("suspended".into()));
    let rule = &config.fee_rules.unwrap()[0];
    assert_eq!(rule.card_origin, Some(PaymentProviderConfigFeeRuleCardOrigin::Unknown("regional".into())));
}
