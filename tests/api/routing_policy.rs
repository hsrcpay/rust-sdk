use std::collections::BTreeMap;

use hsrcpay::routing_policy::{
    CreateRoutingTestCaseParams, CreateRoutingTestCaseParamsExpect, DeleteRoutingTestCaseParams,
    DiffRoutingPolicyDraftParams, DiffRoutingPolicyVersionParams, DisableRoutingPolicyParams,
    DiscardRoutingPolicyDraftParams, ListRoutingPolicyVersionsParams, ListRoutingTestCasesParams,
    PublishRoutingPolicyDraftParams, ReplayRoutingPolicyParams, RestoreRoutingPolicyVersionParams,
    RetrieveRoutingPolicyParams, RetrieveRoutingPolicyVersionParams, RoutingPolicyActiveStatus,
    RoutingPolicyDraftDiffResultChangedField, RoutingPolicySimulateResultCascadeDecision,
    RoutingPolicySimulateResultPolicySource, RoutingPolicySimulateResultRouteKind,
    RoutingPolicySimulateResultRoutingOrigin, RoutingPolicySimulateResultStepContinueOn, RoutingPolicyVersionStatus,
    RoutingTestCaseResultMismatch, RunRoutingTestCaseParams, RunRoutingTestCaseParamsSource,
    SaveRoutingPolicyDraftParams, SaveRoutingPolicyDraftParamsLayoutValue, SimulateRoutingPolicyParams,
    SimulateRoutingPolicyParamsOutcome, SimulateRoutingPolicyParamsSource, UpdateRoutingTestCaseParams,
    ValidateRoutingPolicyParams,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
    requests,
};

fn document() -> Value {
    json!({
        "rules": [{
            "id": "rr_1",
            "name": "TR cards",
            "enabled": true,
            "when": { "all": [{ "field": "currency", "op": "eq", "value": "TRY" }] },
            "route": { "kind": "steps", "steps": [{ "id": "st_1", "target": { "kind": "config", "config_id": "ppc_a" } }] },
        }],
        "default_route": { "kind": "autopilot" },
    })
}

fn policy_version(status: &str, version: Value) -> Value {
    json!({
        "object": "routing_policy",
        "id": "rpol_test_2",
        "account_id": "acc_test_1",
        "version": version,
        "status": status,
        "document": document(),
        "document_hash": "dh_1",
        "layout": { "rr_1": { "x": 10, "y": 20.5 } },
        "created_by": "usr_1",
        "published_by": null,
        "published_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn validation() -> Value {
    json!({
        "errors": [],
        "warnings": [{ "path": "rules[0].route.steps[0]", "code": "config_disabled", "message": "Config is disabled" }],
    })
}

fn diff() -> Value {
    json!({
        "base_version": 2,
        "added": [{ "id": "rr_2", "name": "US cards" }],
        "removed": [],
        "changed": [{ "id": "rr_1", "name": "TR cards", "fields": ["when", "route"] }],
        "default_route_changed": false,
        "unchanged": false,
    })
}

fn sample() -> BTreeMap<String, Value> {
    serde_json::from_value(
        json!({ "amount_minor": 25000, "currency": "TRY", "method": { "kind": "card", "brand": "troy" } }),
    )
    .unwrap()
}

fn test_case() -> Value {
    json!({
        "object": "routing_test_case",
        "id": "rtc_1",
        "name": "TR troy goes to ppc_a",
        "sample": sample(),
        "expect": { "matched_rule_id": "rr_1", "first_config_id": "ppc_a", "blocked": null },
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
    })
}

#[tokio::test]
async fn retrieve_reads_the_active_policy_and_the_draft() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({
            "active": policy_version("active", json!(2)),
            "draft": policy_version("draft", Value::Null),
            "draft_validation": validation(),
        })))
        .mount(&server)
        .await;

    let policy = client(&server).routing_policy().retrieve(RetrieveRoutingPolicyParams::new()).await.unwrap();
    let active = policy.active.unwrap();
    assert_eq!(active.status, RoutingPolicyActiveStatus::Active);
    assert_eq!(active.version, Some(2));
    assert_eq!(active.document["rules"][0]["id"], "rr_1");
    assert_eq!(active.layout.as_ref().unwrap()["rr_1"].y, 20.5);
    let draft = policy.draft.unwrap();
    assert_eq!(draft.status, RoutingPolicyActiveStatus::Draft);
    assert_eq!(draft.version, None);
    assert_eq!(policy.draft_validation.unwrap().warnings[0].code, "config_disabled");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_reads_no_policy_as_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({ "active": null, "draft": null })))
        .mount(&server)
        .await;

    let params = RetrieveRoutingPolicyParams::new().account_id("acc_test_1");
    let policy = client(&server).routing_policy().retrieve(params).await.unwrap();
    assert_eq!(policy.active, None);
    assert_eq!(policy.draft, None);
    assert_eq!(policy.draft_validation, None);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn disable_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/routing-policy"))
        .respond_with(ok(json!({ "disabled": true, "policy_id": "rpol_test_2", "version": 2 })))
        .mount(&server)
        .await;

    let params = DisableRoutingPolicyParams::new().account_id("acc_test_1");
    let result = client(&server).routing_policy().disable(params).await.unwrap();
    assert!(result.disabled);
    assert_eq!(result.version, Some(2));
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn validate_sends_the_document() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/validate"))
        .respond_with(ok(validation()))
        .mount(&server)
        .await;

    let params = ValidateRoutingPolicyParams::new(document()).account_id("acc_test_1");
    let result = client(&server).routing_policy().validate(params).await.unwrap();
    assert!(result.errors.is_empty());
    assert_eq!(result.warnings[0].path, "rules[0].route.steps[0]");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({ "document": document() }));
}

#[tokio::test]
async fn simulate_sends_the_sample() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/simulate"))
        .respond_with(ok(json!({
            "policy_source": "document",
            "routing_origin": "policy",
            "matched_rule_id": "rr_1",
            "route_kind": "steps",
            "blocked": null,
            "steps": [{
                "config_id": "ppc_a", "provider_identifier": "stripe", "method_key": "card:troy",
                "policy_step_id": "st_1", "continue_on": ["soft_decline"], "estimated_cost_minor": "75",
                "customer_action": "three_ds", "card_flow": null, "preconditions": [],
            }],
            "rejected": [{ "config_id": "ppc_b", "reason": "currency_not_supported" }],
            "cascade": [{
                "step_index": 0, "config_id": "ppc_a", "outcome": "soft_decline", "decision": "next",
                "reason": "continue_on",
            }],
            "warnings": [],
        })))
        .mount(&server)
        .await;

    let params = SimulateRoutingPolicyParams::new(sample(), SimulateRoutingPolicyParamsSource::Document)
        .document(document())
        .outcomes([SimulateRoutingPolicyParamsOutcome::SoftDecline])
        .account_id("acc_test_1");
    let simulation = client(&server).routing_policy().simulate(params).await.unwrap();
    assert_eq!(simulation.policy_source, RoutingPolicySimulateResultPolicySource::Document);
    assert_eq!(simulation.routing_origin, RoutingPolicySimulateResultRoutingOrigin::Policy);
    assert_eq!(simulation.route_kind, Some(RoutingPolicySimulateResultRouteKind::Steps));
    assert_eq!(simulation.steps[0].continue_on, [RoutingPolicySimulateResultStepContinueOn::SoftDecline]);
    assert_eq!(simulation.rejected[0].reason, "currency_not_supported");
    assert_eq!(simulation.cascade[0].decision, RoutingPolicySimulateResultCascadeDecision::Next);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({ "sample": sample(), "source": "document", "document": document(), "outcomes": ["soft_decline"] })
    );
}

#[tokio::test]
async fn replay_sends_the_window() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/replay"))
        .respond_with(ok(json!({
            "days": 7, "payments_considered": 120, "changed": 9,
            "active_rule_hits": { "rr_1": 80 }, "draft_rule_hits": { "rr_1": 71, "rr_2": 9 },
        })))
        .mount(&server)
        .await;

    let result = client(&server).routing_policy().replay(ReplayRoutingPolicyParams::new().days(7)).await.unwrap();
    assert_eq!(result.changed, 9);
    assert_eq!(result.draft_rule_hits["rr_2"], 9);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(query(&request).is_empty());
    assert_eq!(body(&request), json!({ "days": 7 }));
}

#[tokio::test]
async fn draft_save_sends_a_put_once() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/routing-policy/draft"))
        .respond_with(ok(json!({ "draft": policy_version("draft", Value::Null), "validation": validation() })))
        .mount(&server)
        .await;

    let rules: BTreeMap<String, Value> = serde_json::from_value(document()).unwrap();
    let layout = BTreeMap::from([("rr_1".to_owned(), SaveRoutingPolicyDraftParamsLayoutValue::new(10, 20.5))]);
    let params = SaveRoutingPolicyDraftParams::new(rules).layout(Some(layout)).account_id("acc_test_1");
    let saved = client(&server).routing_policy().draft().save(params).await.unwrap();
    assert_eq!(saved.draft.status, RoutingPolicyActiveStatus::Draft);
    assert_eq!(saved.validation.warnings.len(), 1);

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({ "document": document(), "layout": { "rr_1": { "x": 10.0, "y": 20.5 } } }));
}

#[tokio::test]
async fn draft_save_is_never_retried() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(503)).mount(&server).await;

    let params = SaveRoutingPolicyDraftParams::new(BTreeMap::new());
    let error = client(&server).routing_policy().draft().save(params).await.unwrap_err();
    assert_eq!(error.status(), Some(503));
    assert_eq!(requests(&server).await.len(), 1, "every save writes a new draft revision");
}

#[tokio::test]
async fn a_retrieved_document_can_be_saved_back_unchanged() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok(json!({ "active": policy_version("active", json!(2)), "draft": null })))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .respond_with(ok(json!({ "draft": policy_version("draft", Value::Null), "validation": validation() })))
        .mount(&server)
        .await;

    let client = client(&server);
    let active = client.routing_policy().retrieve(RetrieveRoutingPolicyParams::new()).await.unwrap().active.unwrap();
    let document: BTreeMap<String, Value> = serde_json::from_value(active.document.clone()).unwrap();
    client.routing_policy().draft().save(SaveRoutingPolicyDraftParams::new(document)).await.unwrap();

    let sent = requests(&server).await;
    assert_eq!(body(&sent[1])["document"], active.document);
}

#[tokio::test]
async fn draft_discard_diff_and_publish_use_their_routes() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/routing-policy/draft"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/v1/routing-policy/draft/diff")).respond_with(ok(diff())).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/draft/publish"))
        .respond_with(ok(json!({ "policy": policy_version("active", json!(3)), "diff": diff(), "warnings": [] })))
        .mount(&server)
        .await;

    let client = client(&server);
    let draft = client.routing_policy().draft();
    draft.discard(DiscardRoutingPolicyDraftParams::new().account_id("acc_test_1")).await.unwrap();
    let changes = draft.diff(DiffRoutingPolicyDraftParams::new()).await.unwrap();
    assert_eq!(changes.base_version, Some(2));
    assert_eq!(changes.added[0].id, "rr_2");
    assert_eq!(
        changes.changed[0].fields,
        [RoutingPolicyDraftDiffResultChangedField::When, RoutingPolicyDraftDiffResultChangedField::Route]
    );
    let published =
        draft.publish(PublishRoutingPolicyDraftParams::new("dh_1").acknowledge_failing_tests(true)).await.unwrap();
    assert_eq!(published.policy.version, Some(3));

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 3);
    assert_eq!(query(&sent[0]), pairs(&[("account_id", "acc_test_1")]));
    assert!(sent[0].body.is_empty());
    assert_generated_idempotency_key(&sent[2]);
    assert_eq!(body(&sent[2]), json!({ "document_hash": "dh_1", "acknowledge_failing_tests": true }));
}

#[tokio::test]
async fn versions_list_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/versions"))
        .respond_with(page(vec![json!({
            "object": "routing_policy_version", "id": "rpol_test_1", "version": 1, "status": "archived",
            "published_by": "usr_1", "published_at": "2026-06-01T09:09:18.120Z", "rule_count": 3,
        })]))
        .mount(&server)
        .await;

    let params = ListRoutingPolicyVersionsParams::new().account_id("acc_test_1");
    let versions = client(&server).routing_policy().versions().list(params).await.unwrap();
    assert_eq!(versions.data[0].status, RoutingPolicyVersionStatus::Archived);
    assert_eq!(versions.data[0].rule_count, 3);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn versions_retrieve_diff_and_restore_use_their_routes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/versions/rpol_test_1"))
        .respond_with(ok(policy_version("archived", json!(1))))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/versions/rpol_test_1/diff"))
        .respond_with(ok(diff()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/versions/rpol_test_1/restore"))
        .respond_with(ok(json!({ "draft": policy_version("draft", Value::Null), "validation": validation() })))
        .mount(&server)
        .await;

    let client = client(&server);
    let versions = client.routing_policy().versions();
    let version = versions.retrieve("rpol_test_1", RetrieveRoutingPolicyVersionParams::new()).await.unwrap();
    assert_eq!(version.status, RoutingPolicyActiveStatus::Archived);
    assert_eq!(version.version, Some(1));
    assert!(!versions.diff("rpol_test_1", DiffRoutingPolicyVersionParams::new()).await.unwrap().unchanged);
    let restored = versions
        .restore("rpol_test_1", RestoreRoutingPolicyVersionParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert_eq!(restored.draft.status, RoutingPolicyActiveStatus::Draft);

    let sent = requests(&server).await;
    assert_generated_idempotency_key(&sent[2]);
    assert_eq!(query(&sent[2]), pairs(&[("account_id", "acc_test_1")]));
    assert!(sent[2].body.is_empty());
}

#[tokio::test]
async fn test_cases_list_create_update_and_delete() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/routing-policy/test-cases"))
        .respond_with(ok(json!([test_case()])))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/test-cases"))
        .respond_with(created(test_case()))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/v1/routing-policy/test-cases/rtc_1"))
        .respond_with(ok(test_case()))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/routing-policy/test-cases/rtc_1"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    let client = client(&server);
    let cases = client.routing_policy().test_cases();
    let listed = cases.list(ListRoutingTestCasesParams::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(listed[0].expect.first_config_id.as_deref(), Some("ppc_a"));
    assert_eq!(listed[0].expect.blocked, None);

    let expect = CreateRoutingTestCaseParamsExpect::new().matched_rule_id("rr_1").first_config_id("ppc_a");
    let created = cases
        .create(
            CreateRoutingTestCaseParams::new("TR troy goes to ppc_a", sample(), expect.clone())
                .account_id("acc_test_1"),
        )
        .await
        .unwrap();
    assert_eq!(created.id, "rtc_1");
    cases.update("rtc_1", UpdateRoutingTestCaseParams::new("Renamed", sample(), expect)).await.unwrap();
    cases.delete("rtc_1", DeleteRoutingTestCaseParams::new()).await.unwrap();

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 4);
    assert_eq!(query(&sent[0]), pairs(&[("account_id", "acc_test_1")]));
    assert_generated_idempotency_key(&sent[1]);
    assert_eq!(query(&sent[1]), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&sent[1]),
        json!({
            "name": "TR troy goes to ppc_a",
            "sample": sample(),
            "expect": { "matched_rule_id": "rr_1", "first_config_id": "ppc_a" },
        })
    );
    assert_eq!(idempotency_key(&sent[2]), None);
    assert_eq!(body(&sent[2])["name"], "Renamed");
    assert!(sent[3].body.is_empty());
}

#[tokio::test]
async fn test_cases_run_reads_the_results() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/routing-policy/test-cases/run"))
        .respond_with(ok(json!({
            "source": "draft",
            "passed": 0,
            "failed": 1,
            "results": [{
                "test_case_id": "rtc_1", "name": "TR troy goes to ppc_a", "passed": false,
                "actual": { "matched_rule_id": "rr_2", "first_config_id": "ppc_b", "blocked": false },
                "mismatches": ["matched_rule_id", "first_config_id"],
            }],
        })))
        .mount(&server)
        .await;

    let params = RunRoutingTestCaseParams::new(RunRoutingTestCaseParamsSource::Draft);
    let run = client(&server).routing_policy().test_cases().run(params).await.unwrap();
    assert_eq!(run.failed, 1);
    let result = &run.results[0];
    assert!(!result.passed);
    assert_eq!(result.actual.first_config_id.as_deref(), Some("ppc_b"));
    assert_eq!(result.mismatches[0], RoutingTestCaseResultMismatch::MatchedRuleId);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "source": "draft" }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = policy_version("scheduled", json!(4));
    newer["a_new_field"] = json!({ "nested": true });
    newer["document"]["rules"][0]["new_rule_field"] = json!(1);
    Mock::given(method("GET"))
        .respond_with(ok(json!({ "active": newer, "draft": null, "next": {} })))
        .mount(&server)
        .await;

    let policy = client(&server).routing_policy().retrieve(RetrieveRoutingPolicyParams::new()).await.unwrap();
    let active = policy.active.unwrap();
    assert_eq!(active.status, RoutingPolicyActiveStatus::Unknown("scheduled".into()));
    assert_eq!(active.document["rules"][0]["new_rule_field"], 1);
}
