use std::collections::BTreeMap;

use hsrcpay::Currency;
use hsrcpay::payments::{CardAuthentication, MethodKind};
use hsrcpay::routing_policy::{
    AmountRange, BinRange, CardNetwork, ListPolicyVersions, PolicySource, PolicyStatus, RejectReason, RetrievePolicy,
    RoutingRule, RoutingStrategy, RuleConditions, RuleTarget, SampleCard, SampleMethod, SamplePreferences, SavePolicy,
    SimulateRouting, SimulatedOrigin, SimulationSample, ThreeDsEnrollment,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, ok, only_request, page, query};
use crate::routing_plans::step;

fn policy() -> Value {
    json!({
        "object": "routing_policy",
        "id": "rpol_test_2",
        "account_id": "acc_test_1",
        "version": 2,
        "status": "active",
        "layout": null,
        "created_by": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "rules": [
            {
                "object": "routing_policy_rule",
                "id": "rpr_1",
                "priority": 1,
                "when": {
                    "currencies": ["TRY"],
                    "amountMinor": { "min": "1000", "max": "500000" },
                    "cardNetworks": ["troy"],
                    "binRanges": [{ "from": "979200", "to": "979299" }],
                },
                "then": { "configIds": ["ppc_a", "ppc_b"], "strategy": "weighted", "weights": { "ppc_a": 3, "ppc_b": 1 } },
            },
            {
                "object": "routing_policy_rule",
                "id": "rpr_2",
                "priority": 2,
                "when": {},
                "then": { "configIds": ["ppc_c"], "strategy": "cheapest" },
            },
        ],
    })
}

fn pairs<const N: usize>(expected: [(&str, &str); N]) -> Vec<(String, String)> {
    expected.map(|(key, value)| (key.to_owned(), value.to_owned())).to_vec()
}

#[tokio::test]
async fn retrieve_reads_the_active_policy() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/routing-policy")).respond_with(ok(policy())).mount(&server).await;

    let policy = client(&server).routing_policy().retrieve().await.unwrap().unwrap();
    assert_eq!(policy.version, 2);
    assert_eq!(policy.status, PolicyStatus::Active);
    let rule = &policy.rules[0];
    assert_eq!(rule.when.currencies.as_deref(), Some(&[Currency::Try][..]));
    let amount = rule.when.amount_minor.clone().unwrap();
    assert_eq!((amount.min, amount.max), (Some(1000), Some(500000)));
    assert_eq!(rule.when.card_networks.as_deref(), Some(&[CardNetwork::Troy][..]));
    assert_eq!(rule.then.strategy, RoutingStrategy::Weighted);
    assert_eq!(rule.then.weights.as_ref().unwrap()["ppc_a"], 3.0);
    assert_eq!(policy.rules[1].when, RuleConditions::new());
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_reads_no_policy_as_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/routing-policy")).respond_with(ok(Value::Null)).mount(&server).await;

    let policy =
        client(&server).routing_policy().retrieve_with(RetrievePolicy::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(policy, None);
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn save_sends_the_rules() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({
            "policy": policy(),
            "warnings": [{ "path": "rules[1].when", "code": "shadowed_rule", "message": "Never matches" }],
        })))
        .mount(&server)
        .await;

    let first = RoutingRule::new(
        RuleTarget::new(["ppc_a".to_owned(), "ppc_b".to_owned()], RoutingStrategy::Weighted)
            .weights(BTreeMap::from([("ppc_a".to_owned(), 3.0)])),
    )
    .when(
        RuleConditions::new()
            .currencies([Currency::Try])
            .amount_minor(AmountRange::new().min(1000))
            .method_kinds([MethodKind::Card])
            .bin_ranges([BinRange::new("979200", "979299")]),
    );
    let params = SavePolicy::new([first]).account_id("acc_test_1").layout(json!({ "nodes": [] }));
    let saved = client(&server).routing_policy().save(params).await.unwrap();
    assert_eq!(saved.policy.id, "rpol_test_2");
    assert_eq!(saved.warnings[0].code, "shadowed_rule");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "rules": [{
                "then": { "configIds": ["ppc_a", "ppc_b"], "strategy": "weighted", "weights": { "ppc_a": 3.0 } },
                "when": {
                    "methodKinds": ["card"],
                    "currencies": ["TRY"],
                    "amountMinor": { "min": 1000 },
                    "binRanges": [{ "from": "979200", "to": "979299" }],
                },
            }],
            "layout": { "nodes": [] },
        })
    );
}

#[test]
fn a_saved_rule_can_be_sent_back() {
    let policy: hsrcpay::routing_policy::Policy = serde_json::from_value(policy()).unwrap();
    let rules: Vec<RoutingRule> = policy.rules.into_iter().map(RoutingRule::from).collect();
    let sent = serde_json::to_value(&rules).unwrap();
    assert_eq!(sent[0]["when"]["amountMinor"], json!({ "min": 1000, "max": 500000 }));
    assert_eq!(sent[1]["then"], json!({ "configIds": ["ppc_c"], "strategy": "cheapest" }));
}

#[tokio::test]
async fn disable_archives_the_policy() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({ "disabled": true, "policy_id": "rpol_test_2", "version": 2 })))
        .mount(&server)
        .await;

    let disabled = client(&server).routing_policy().disable().await.unwrap();
    assert!(disabled.disabled);
    assert_eq!(disabled.version, Some(2));
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn disable_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({ "disabled": false, "policy_id": null, "version": null })))
        .mount(&server)
        .await;

    let disabled = client(&server)
        .routing_policy()
        .disable_with(hsrcpay::routing_policy::DisablePolicy::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert!(!disabled.disabled);
    assert_eq!(disabled.policy_id, None);
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn simulate_sends_the_sample() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/simulate"))
        .respond_with(ok(json!({
            "policy_source": "candidate",
            "routing_origin": "policy",
            "steps": [step()],
            "rejected": [{ "configId": "ppc_b", "reason": "currency_not_supported" }],
            "warnings": [],
        })))
        .mount(&server)
        .await;

    let card = SampleCard::new(CardNetwork::Troy)
        .three_ds(ThreeDsEnrollment::Enrolled)
        .bin("979200")
        .issuer_requires_three_ds(false);
    let sample = SimulationSample::new(25_000, Currency::Try, SampleMethod::Card(card))
        .installments(3u32)
        .seed(7u32)
        .preferences(SamplePreferences::new().card_authentication(CardAuthentication::Required));
    let rules = [RoutingRule::new(RuleTarget::new(["ppc_a".to_owned()], RoutingStrategy::Ordered))];
    let params = SimulateRouting::new(sample).rules(rules).account_id("acc_test_1");
    let simulation = client(&server).routing_policy().simulate(params).await.unwrap();
    assert_eq!(simulation.policy_source, PolicySource::Candidate);
    assert_eq!(simulation.routing_origin, SimulatedOrigin::Policy);
    assert_eq!(simulation.steps[0].method_key, "card:visa");
    assert_eq!(simulation.rejected[0].reason, RejectReason::CurrencyNotSupported);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "sample": {
                "amount_minor": 25000,
                "currency": "TRY",
                "method": {
                    "kind": "card", "brand": "troy", "bin": "979200", "three_ds": "enrolled",
                    "issuer_requires_three_ds": false,
                },
                "installments": 3,
                "preferences": { "card_authentication": "required" },
                "seed": 7,
            },
            "rules": [{ "then": { "configIds": ["ppc_a"], "strategy": "ordered" } }],
        })
    );
}

#[test]
fn sample_methods_have_the_api_shape() {
    let cases = [
        (
            SampleMethod::Crypto { asset: "usdc".into(), network: "solana".into() },
            json!({ "kind": "crypto", "asset": "usdc", "network": "solana" }),
        ),
        (
            SampleMethod::Wallet { method_key: "wallet:papara".into() },
            json!({ "kind": "wallet", "method_key": "wallet:papara" }),
        ),
        (
            SampleMethod::BankTransfer { method_key: "bank_transfer:eft".into() },
            json!({ "kind": "bank_transfer", "method_key": "bank_transfer:eft" }),
        ),
    ];
    for (method, expected) in cases {
        assert_eq!(serde_json::to_value(&method).unwrap(), expected);
    }
}

fn version() -> Value {
    json!({
        "object": "routing_policy_version",
        "id": "rpol_test_1",
        "version": 1,
        "status": "archived",
        "created_by": "usr_1",
        "created_at": "2026-06-12T09:09:18.120Z",
        "rule_count": 3,
    })
}

#[tokio::test]
async fn versions_list_sends_the_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/versions"))
        .respond_with(page(vec![version()]))
        .mount(&server)
        .await;

    let versions = client(&server)
        .routing_policy()
        .versions()
        .list(ListPolicyVersions::new().page(1u32).limit(10u32))
        .await
        .unwrap();
    assert_eq!(versions.data[0].status, PolicyStatus::Archived);
    assert_eq!(versions.data[0].rule_count, 3);
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("limit", "10"), ("page", "1")]));
}

#[tokio::test]
async fn versions_retrieve_reads_one_version() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/versions/rpol_test_2"))
        .respond_with(ok(policy()))
        .mount(&server)
        .await;

    let versions = client(&server);
    let versions = versions.routing_policy().versions();
    let policy = versions.retrieve("rpol_test_2").await.unwrap();
    assert_eq!(policy.rules.len(), 2);
    versions.retrieve_with("rpol_test_2", RetrievePolicy::new().account_id("acc_test_1")).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].url.query(), Some("account_id=acc_test_1"));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = policy();
    newer["status"] = json!("draft");
    newer["rules"][0]["when"]["deviceTypes"] = json!(["mobile"]);
    newer["rules"][0]["when"]["cardNetworks"] = json!(["rupay"]);
    newer["rules"][0]["then"]["strategy"] = json!("success_rate");
    newer["rules"][0]["then"]["fallback"] = json!(true);
    newer["new_field"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let policy = client(&server).routing_policy().retrieve().await.unwrap().unwrap();
    assert_eq!(policy.status, PolicyStatus::Unknown("draft".into()));
    let rule = &policy.rules[0];
    assert_eq!(rule.then.strategy, RoutingStrategy::Unknown("success_rate".into()));
    assert_eq!(rule.when.card_networks.as_deref(), Some(&[CardNetwork::Unknown("rupay".into())][..]));
}
