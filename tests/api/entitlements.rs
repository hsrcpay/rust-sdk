use hsrcpay::entitlements::{
    AdjustCreditLedger, CheckEntitlement, CreateEntitlementGrant, CreditLedgerEntryType, EntitlementCheckCode,
    EntitlementSourceType, EntitlementUsage, EntitlementWarning, GrantMode, ListActiveEntitlements, ListCreditLedger,
    ListEntitlementGrants, RevokeEntitlementGrant,
};
use hsrcpay::features::{CapacityEntitlement, EntitlementValue};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, created, ok, only_request, page, query};

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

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

    let params = CheckEntitlement::new("ai-credits")
        .account_id("acc_test_1")
        .customer_external_reference("crm-1042")
        .quantity(25u64)
        .consume(true)
        .idempotency_key("job-8f2c");
    let result = client(&server).entitlements().check(params).await.unwrap();
    assert!(result.allowed);
    assert_eq!(result.code, None);
    assert_eq!(result.usage, Some(EntitlementUsage::Decimal("975".into())));
    assert_eq!(result.warning, Some(EntitlementWarning::NearLimit));
    assert!(matches!(result.effective, Some(EntitlementValue::Credit(_))));

    let request = only_request(&server).await;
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

    let result = client(&server)
        .entitlements()
        .check(CheckEntitlement::new("seats").customer_id("cus_test_1").current_usage(5u64))
        .await
        .unwrap();
    assert!(!result.allowed);
    assert_eq!(result.code, Some(EntitlementCheckCode::LimitReached));
    assert_eq!(result.usage, Some(EntitlementUsage::Count(5)));
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn active_reads_the_resolved_entitlements() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([active()])))
        .mount(&server)
        .await;

    let active = client(&server).customers().entitlements().active("cus_test_1").await.unwrap();
    assert_eq!(active[0].feature.lookup_key, "seats");
    assert_eq!(active[0].effective, EntitlementValue::Capacity(CapacityEntitlement::new(50u64)));
    assert_eq!(active[0].sources[0].r#type, EntitlementSourceType::Grant);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn active_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([])))
        .mount(&server)
        .await;

    let active = client(&server)
        .customers()
        .entitlements()
        .active_with("cus_test_1", ListActiveEntitlements::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert!(active.is_empty());
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn grants_list_sends_the_page() {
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
        .list("cus_test_1", ListEntitlementGrants::new().limit(5u32))
        .await
        .unwrap();
    assert_eq!(grants.data[0].mode, GrantMode::Replace);
    assert_eq!(grants.data[0].expires_at, None);
    assert_eq!(query(&only_request(&server).await), pairs(&[("limit", "5")]));
}

#[tokio::test]
async fn grants_create_sends_the_value() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants"))
        .respond_with(created(grant()))
        .mount(&server)
        .await;

    let params =
        CreateEntitlementGrant::new("feat_test_1", EntitlementValue::Capacity(CapacityEntitlement::new(50u64)))
            .account_id("acc_test_1")
            .mode(GrantMode::Replace)
            .reason("Enterprise deal")
            .expires_at("2027-12-31T00:00:00Z");
    let grant = client(&server).customers().entitlements().grants().create("cus_test_1", params).await.unwrap();
    assert_eq!(grant.id, "grant_test_1");
    assert_eq!(grant.value, EntitlementValue::Capacity(CapacityEntitlement::new(50u64)));
    assert_eq!(grant.reason.as_deref(), Some("Enterprise deal"));

    let request = only_request(&server).await;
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
async fn grants_revoke_sends_a_delete() {
    let server = MockServer::start().await;
    let mut revoked = grant();
    revoked["expires_at"] = json!("2026-06-14T00:00:00.000Z");
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants/grant_test_1"))
        .respond_with(ok(revoked))
        .mount(&server)
        .await;

    let grant = client(&server).customers().entitlements().grants().revoke("cus_test_1", "grant_test_1").await.unwrap();
    assert_eq!(grant.expires_at.as_deref(), Some("2026-06-14T00:00:00.000Z"));
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn grants_revoke_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1/entitlement-grants/grant_test_1"))
        .respond_with(ok(grant()))
        .mount(&server)
        .await;

    client(&server)
        .customers()
        .entitlements()
        .grants()
        .revoke_with("cus_test_1", "grant_test_1", RevokeEntitlementGrant::new().account_id("acc_test_1"))
        .await
        .unwrap();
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
        .list("cus_test_1", ListCreditLedger::new().feature("ai-credits").limit(50u32))
        .await
        .unwrap();
    let entry = &entries.data[0];
    assert_eq!(entry.r#type, CreditLedgerEntryType::Consume);
    assert_eq!(entry.amount, "-25");
    assert_eq!(entry.source_id.as_deref(), Some("cle_test_0"));
    assert_eq!(entry.period_start, None);

    assert_eq!(query(&only_request(&server).await), pairs(&[("feature", "ai-credits"), ("limit", "50")]));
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

    let params = AdjustCreditLedger::new("ai-credits", "250", "Goodwill credit for the outage", "sup-311-credit")
        .account_id("acc_test_1");
    let adjustment =
        client(&server).customers().entitlements().credit_ledger().adjust("cus_test_1", params).await.unwrap();
    assert_eq!(adjustment.balance, "1225");
    assert!(!adjustment.replayed);
    assert_eq!(adjustment.entries[0].source_id, None);

    let request = only_request(&server).await;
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
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/active-entitlements"))
        .respond_with(ok(json!([newer])))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/entitlements/check"))
        .respond_with(ok(json!({
            "allowed": false,
            "code": "suspended",
            "effective": null,
            "usage": { "used": 1 },
            "warning": "throttled",
        })))
        .mount(&server)
        .await;

    let active = client(&server).customers().entitlements().active("cus_test_1").await.unwrap();
    assert_eq!(active[0].sources[0].r#type, EntitlementSourceType::Unknown("promotion".into()));

    let result =
        client(&server).entitlements().check(CheckEntitlement::new("seats").customer_id("cus_test_1")).await.unwrap();
    assert_eq!(result.code, Some(EntitlementCheckCode::Unknown("suspended".into())));
    assert_eq!(result.usage, Some(EntitlementUsage::Other(json!({ "used": 1 }))));
    assert_eq!(result.warning, Some(EntitlementWarning::Unknown("throttled".into())));
}
