use hsrcpay::entitlements::{
    AdjustCreditLedgerParams, CreateEntitlementGrantParams, CreateEntitlementGrantParamsValue,
    CreateEntitlementGrantParamsValueCapacity, CreateEntitlementGrantParamsValueCapacityLimit, CreditLedgerEntryType,
    CustomerEntitlementScopeParams, EntitlementCheckParams, EntitlementCheckResultCode, EntitlementCheckResultUsage,
    EntitlementCheckResultWarning, EntitlementGrantMode, ListCreditLedgerParams, ListEntitlementGrantsParams,
    ResolvedEntitlementEffective, ResolvedEntitlementEffectiveCapacityLimit, ResolvedEntitlementFeatureAggregation,
    ResolvedEntitlementFeatureType, ResolvedEntitlementSourceType, RevokeEntitlementGrantParams,
};
use hsrcpay::routing_policy::RoutingPolicyVersionStatus;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{assert_generated_idempotency_key, body, client, created, ok, only_request, page, pairs, query};

fn grant() -> Value {
    json!({
        "id": "grant_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "feature_id": "feat_test_1",
        "value": { "type": "capacity", "limit": 50 },
        "mode": "replace",
        "reason": "Enterprise deal",
        "starts_at": "2026-06-13T09:09:18.120Z",
        "expires_at": null,
        "created_by": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
    })
}

fn ledger_entry() -> Value {
    json!({
        "id": "cle_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "feature_id": "feat_test_2",
        "type": "CONSUME",
        "amount": "-25",
        "period_start": null,
        "expires_at": null,
        "source_type": "entitlement_check",
        "source_id": "cle_test_0",
        "idempotency_key": "check:job-8f2c",
        "created_at": "2026-06-13T09:09:18.120Z",
    })
}

fn active() -> Value {
    json!({
        "feature": {
            "id": "feat_test_1",
            "account_id": "ac_test_1",
            "lookup_key": "seats",
            "name": "Seats",
            "description": null,
            "type": "capacity",
            "aggregation": "sum",
            "config_kind": null,
            "allowed_values": null,
            "unit_label": "seat",
            "meter_id": null,
            "status": "active",
            "metadata": {},
            "created_at": "2026-06-13T09:09:18.120Z",
            "updated_at": "2026-06-13T09:10:40.232Z",
        },
        "effective": { "type": "capacity", "limit": 50 },
        "sources": [
            { "type": "grant", "id": "grant_test_1", "value": { "type": "capacity", "limit": 50 } },
        ],
    })
}

fn capacity(limit: i64) -> ResolvedEntitlementEffectiveCapacityLimit {
    ResolvedEntitlementEffectiveCapacityLimit::Integer(limit)
}

#[tokio::test]
async fn check_sends_the_body_and_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/entitlements/check"))
        .respond_with(ok(json!({
            "allowed": true,
            "effective": { "type": "credit", "amount": "1000", "grant": "once" },
            "usage": "975",
            "warning": "near_limit",
        })))
        .mount(&server)
        .await;

    let params = EntitlementCheckParams::new("ai-credits")
        .account_id("acc_test_1")
        .customer_external_reference(Some("crm-1042".into()))
        .quantity(25)
        .consume(true)
        .idempotency_key(Some("job-8f2c".into()));
    let result = client(&server).entitlements().check(params).await.unwrap();
    assert!(result.allowed);
    assert_eq!(result.code, None);
    assert_eq!(result.usage, Some(EntitlementCheckResultUsage::String("975".into())));
    assert_eq!(result.warning, Some(EntitlementCheckResultWarning::NearLimit));
    match result.effective {
        Some(ResolvedEntitlementEffective::Credit(credit)) => assert_eq!(credit.amount, "1000"),
        other => panic!("unexpected {other:?}"),
    }

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "lookup_key": "ai-credits",
            "customer_external_reference": "crm-1042",
            "quantity": 25,
            "consume": true,
            "idempotency_key": "job-8f2c",
        })
    );
}

#[tokio::test]
async fn check_reads_a_denial() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ok(json!({
            "allowed": false,
            "code": "limit_reached",
            "effective": { "type": "capacity", "limit": 5 },
            "usage": 5,
        })))
        .mount(&server)
        .await;

    let params = EntitlementCheckParams::new("seats").customer_id(Some("cus_test_1".into())).current_usage(Some(5));
    let result = client(&server).entitlements().check(params).await.unwrap();
    assert!(!result.allowed);
    assert_eq!(result.code, Some(EntitlementCheckResultCode::LimitReached));
    assert_eq!(result.usage, Some(EntitlementCheckResultUsage::Number(5.0)));
    match result.effective {
        Some(ResolvedEntitlementEffective::Capacity(value)) => assert_eq!(value.limit, capacity(5)),
        other => panic!("unexpected {other:?}"),
    }

    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(body(&request), json!({ "lookup_key": "seats", "customer_id": "cus_test_1", "current_usage": 5 }));
}

#[tokio::test]
async fn active_reads_the_resolved_entitlements() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([active()])))
        .mount(&server)
        .await;

    let active = client(&server)
        .customers()
        .entitlements()
        .active("cus_test_1", CustomerEntitlementScopeParams::new())
        .await
        .unwrap();
    let feature = &active[0].feature;
    assert_eq!(feature.lookup_key, "seats");
    assert_eq!(feature.r#type, ResolvedEntitlementFeatureType::Capacity);
    assert_eq!(feature.aggregation, ResolvedEntitlementFeatureAggregation::Sum);
    assert_eq!(feature.status, RoutingPolicyVersionStatus::Active);
    match &active[0].effective {
        ResolvedEntitlementEffective::Capacity(value) => assert_eq!(value.limit, capacity(50)),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(active[0].sources[0].r#type, ResolvedEntitlementSourceType::Grant);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn active_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([])))
        .mount(&server)
        .await;

    let active = client(&server)
        .customers()
        .entitlements()
        .active("cus_test_1", CustomerEntitlementScopeParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert!(active.is_empty());
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn grants_list_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants"))
        .respond_with(page(vec![grant()]))
        .mount(&server)
        .await;

    let grants = client(&server)
        .customers()
        .entitlements()
        .grants()
        .list("cus_test_1", ListEntitlementGrantsParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert_eq!(grants.data[0].mode, EntitlementGrantMode::Replace);
    assert_eq!(grants.data[0].expires_at, None);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn grants_create_sends_the_value() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants"))
        .respond_with(created(grant()))
        .mount(&server)
        .await;

    let value = CreateEntitlementGrantParamsValue::Capacity(CreateEntitlementGrantParamsValueCapacity::new(
        CreateEntitlementGrantParamsValueCapacityLimit::Integer(50),
    ));
    let params = CreateEntitlementGrantParams::new("feat_test_1", value)
        .account_id("acc_test_1")
        .mode(EntitlementGrantMode::Replace)
        .reason(Some("Enterprise deal".into()))
        .expires_at(Some("2027-12-31T00:00:00Z".into()));
    let grant = client(&server).customers().entitlements().grants().create("cus_test_1", params).await.unwrap();
    assert_eq!(grant.id, "grant_test_1");
    assert!(matches!(grant.value, ResolvedEntitlementEffective::Capacity(ref value) if value.limit == capacity(50)));
    assert_eq!(grant.reason.as_deref(), Some("Enterprise deal"));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "feature_id": "feat_test_1",
            "value": { "type": "capacity", "limit": 50 },
            "mode": "replace",
            "reason": "Enterprise deal",
            "expires_at": "2027-12-31T00:00:00Z",
        })
    );
}

#[tokio::test]
async fn grants_revoke_sends_a_delete_and_reads_the_grant() {
    let server = MockServer::start().await;
    let mut revoked = grant();
    revoked["expires_at"] = json!("2026-06-14T00:00:00.000Z");
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants/grant_test_1"))
        .respond_with(ok(revoked))
        .mount(&server)
        .await;

    let grant = client(&server)
        .customers()
        .entitlements()
        .grants()
        .revoke("cus_test_1", "grant_test_1", RevokeEntitlementGrantParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert_eq!(grant.expires_at.as_deref(), Some("2026-06-14T00:00:00.000Z"));
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn credit_ledger_list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credit-ledger"))
        .respond_with(page(vec![ledger_entry()]))
        .mount(&server)
        .await;

    let entries = client(&server)
        .customers()
        .entitlements()
        .credit_ledger()
        .list("cus_test_1", ListCreditLedgerParams::new().feature("ai-credits"))
        .await
        .unwrap();
    let entry = &entries.data[0];
    assert_eq!(entry.r#type, CreditLedgerEntryType::Consume);
    assert_eq!(entry.amount, "-25");
    assert_eq!(entry.source_id.as_deref(), Some("cle_test_0"));
    assert_eq!(entry.period_start, None);

    assert_eq!(query(&only_request(&server).await), pairs(&[("feature", "ai-credits")]));
}

#[tokio::test]
async fn credit_ledger_adjust_sends_the_adjustment() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/credit-ledger/adjustments"))
        .respond_with(created(json!({
            "entries": [{
                "id": "cle_test_2",
                "amount": "250",
                "source_id": null,
                "idempotency_key": "adjust:sup-311-credit",
                "created_at": "2026-06-13T09:09:18.120Z",
            }],
            "balance": "1225",
            "replayed": false,
        })))
        .mount(&server)
        .await;

    let params = AdjustCreditLedgerParams::new("ai-credits", "250", "Goodwill credit for the outage", "sup-311-credit")
        .account_id("acc_test_1");
    let adjustment =
        client(&server).customers().entitlements().credit_ledger().adjust("cus_test_1", params).await.unwrap();
    assert_eq!(adjustment.balance, "1225");
    assert!(!adjustment.replayed);
    assert_eq!(adjustment.entries[0].source_id, None);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "feature": "ai-credits",
            "amount": "250",
            "reason": "Goodwill credit for the outage",
            "idempotency_key": "sup-311-credit",
        })
    );
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = active();
    newer["sources"][0]["type"] = json!("promotion");
    newer["sources"][0]["weight"] = json!(2);
    newer["effective"] = json!({ "type": "tiered", "levels": [1, 2] });
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([newer])))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/entitlements/check"))
        .respond_with(ok(json!({ "allowed": false, "code": "suspended", "effective": null, "warning": "throttled" })))
        .mount(&server)
        .await;

    let active = client(&server)
        .customers()
        .entitlements()
        .active("cus_test_1", CustomerEntitlementScopeParams::new())
        .await
        .unwrap();
    assert_eq!(active[0].sources[0].r#type, ResolvedEntitlementSourceType::Unknown("promotion".into()));
    assert_eq!(active[0].effective, ResolvedEntitlementEffective::Unknown);

    let params = EntitlementCheckParams::new("seats").customer_id(Some("cus_test_1".into()));
    let result = client(&server).entitlements().check(params).await.unwrap();
    assert_eq!(result.code, Some(EntitlementCheckResultCode::Unknown("suspended".into())));
    assert_eq!(result.warning, Some(EntitlementCheckResultWarning::Unknown("throttled".into())));
}
