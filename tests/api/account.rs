use hsrcpay::ErrorKind;
use hsrcpay::account::{
    AccountAuditLogAction, AccountAuditLogActorType, AccountCountry, AccountPartnerSuspensionLevel,
    AccountRequirementsStatus, AccountSettingsMode, ListAccountActivityParams, ListAccountActivityParamsActorType,
    ListSettingsAuditParams, UpdateAccountParams, UpdateAccountParamsTimezone, UpdateAccountSettingsParams,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, failure, idempotency_key, ok, only_request, pairs, query, requests,
};

fn requirement() -> Value {
    json!({
        "object": "account_requirement",
        "id": "req_test_1",
        "account_id": "ac_test_1",
        "kind": "company_documents",
        "kyc": true,
        "subject": { "type": "account", "id": "ac_test_1" },
        "asks": ["company_registration"],
        "effects": [{
            "id": "eff_1",
            "stop": "payments.create",
            "when": { "card_country": "foreign" },
            "from": "2026-07-13T09:09:18.120Z",
            "in_force": false,
        }],
        "notice": true,
        "note": "Send the current registration.",
        "status": "open",
        "decision_note": null,
        "next_effect_at": "2026-07-13T09:09:18.120Z",
        "submitted_at": null,
        "decided_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
    })
}

/// What `retrieve` answers: the updated account's fields and the open requirements.
fn account() -> Value {
    let mut account = updated_account();
    account["requirements_status"] = json!("attention_required");
    account["requirements"] = json!([requirement()]);
    account["partner_suspension"] = Value::Null;
    account
}

fn updated_account() -> Value {
    json!({
        "object": "account",
        "id": "ac_test_1",
        "workspace_id": null,
        "name": "Acme",
        "country": "TR",
        "platform_billing_currency": "TRY",
        "timezone": "Europe/Istanbul",
        "prod_account_id": "ac_live_1",
        "deleted": false,
        "metadata": { "tier": "gold" },
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn settings() -> Value {
    json!({
        "object": "account_settings",
        "mode": "sandbox",
        "settings": [{
            "key": "card_data.cache_ttl",
            "group": "card_data",
            "type": "number",
            "label": "Card data cache TTL",
            "description": "How long card data is kept.",
            "value": 600,
            "default": 300,
            "is_overridden": true,
            "schema": { "min": 60, "max": 3600, "step": 60, "unit": "seconds", "options": null },
            "ceiling": null,
            "sensitive": true,
            "updated_at": "2026-06-13T09:10:40.232Z",
            "updated_by": "usr_1",
        }, {
            "key": "currencies.default",
            "group": "currencies",
            "type": "enum",
            "label": "Default currency",
            "description": "Currency used when none is given.",
            "value": "TRY",
            "default": "TRY",
            "is_overridden": false,
            "schema": { "min": null, "max": null, "step": null, "unit": null, "options": ["TRY", "USD"] },
            "ceiling": null,
            "sensitive": false,
            "updated_at": null,
            "updated_by": null,
            "hints": { "flag": true },
        }],
    })
}

fn audit_entry() -> Value {
    json!({
        "object": "account_audit_log",
        "id": "aal_1",
        "account_id": "ac_test_1",
        "actor_type": "api_key",
        "actor_id": "ski_1",
        "action": "settings.updated",
        "resource_type": "account_setting",
        "resource_id": "currencies.default",
        "scope_type": "account",
        "scope_id": "ac_test_1",
        "before": "TRY",
        "after": "USD",
        "request_id": null,
        "created_at": "2026-06-13T09:10:40.232Z",
    })
}

fn activity_event() -> Value {
    json!({
        "id": "123",
        "occurred_at": "2026-06-13T09:10:40.232Z",
        "action": "payment_link.create",
        "category": "CHANGE",
        "outcome": "SUCCESS",
        "severity": "INFO",
        "description": "Payment link created",
    })
}

#[tokio::test]
async fn retrieve_reads_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/accounts/ac_test_1")).respond_with(ok(account())).mount(&server).await;

    let account = client(&server).account().retrieve("ac_test_1").await.unwrap();
    assert_eq!(account.country, AccountCountry::Tr);
    assert_eq!(account.platform_billing_currency, "TRY");
    assert_eq!(account.timezone, "Europe/Istanbul");
    assert_eq!(account.workspace_id, None);
    assert_eq!(account.prod_account_id.as_deref(), Some("ac_live_1"));
    assert_eq!(account.metadata["tier"], "gold");
    assert_eq!(account.requirements_status, AccountRequirementsStatus::AttentionRequired);
    assert_eq!(account.requirements[0].id, "req_test_1");
    assert!(account.partner_suspension.is_none());
}

#[tokio::test]
async fn retrieve_reads_a_partner_suspension() {
    let server = MockServer::start().await;
    let mut suspended = account();
    suspended["partner_suspension"] = json!({
        "partner_id": "ptr_1", "level": "workspace", "reason": "Unpaid plan", "at": "2026-06-13T09:10:40.232Z",
    });
    Mock::given(method("GET")).and(path("/v1/accounts/ac_test_1")).respond_with(ok(suspended)).mount(&server).await;

    let account = client(&server).account().retrieve("ac_test_1").await.unwrap();
    let suspension = account.partner_suspension.unwrap();
    assert_eq!(suspension.partner_id, "ptr_1");
    assert_eq!(suspension.level, AccountPartnerSuspensionLevel::Workspace);
}

#[tokio::test]
async fn requirements_list_reads_every_requirement() {
    let server = MockServer::start().await;
    let mut item = requirement();
    item["can_submit"] = json!(false);
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/requirements"))
        .respond_with(ok(json!([item])))
        .mount(&server)
        .await;

    let requirements = client(&server).account().requirements().list("ac_test_1").await.unwrap();
    assert_eq!(requirements.len(), 1);
    assert_eq!(requirements[0].kind, "company_documents");
    assert_eq!(requirements[0].subject.r#type, "account");
    let effect = &requirements[0].effects[0];
    assert_eq!(effect.stop, "payments.create");
    assert_eq!(effect.when.as_ref().unwrap()["card_country"], "foreign");
    assert!(!effect.in_force);
    assert!(!requirements[0].can_submit);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn requirements_retrieve_reads_the_documents() {
    let server = MockServer::start().await;
    let mut detail = requirement();
    detail["can_submit"] = json!(true);
    detail["documents"] = json!([{
        "id": "doc_1", "ask": "company_registration", "name": "registration.pdf", "content_type": "application/pdf",
        "size_bytes": 48213, "created_at": "2026-06-14T09:09:18.120Z",
    }]);
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/requirements/req_test_1"))
        .respond_with(ok(detail))
        .mount(&server)
        .await;

    let requirement = client(&server).account().requirements().retrieve("ac_test_1", "req_test_1").await.unwrap();
    assert!(requirement.can_submit);
    assert_eq!(requirement.documents[0].ask, "company_registration");
    assert_eq!(requirement.documents[0].size_bytes, 48213);
    only_request(&server).await;
}

#[tokio::test]
async fn requirements_submit_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut submitted = requirement();
    submitted["status"] = json!("pending_review");
    submitted["submitted_at"] = json!("2026-06-14T09:10:00.000Z");
    Mock::given(method("POST"))
        .and(path("/v1/accounts/ac_test_1/requirements/req_test_1/submit"))
        .respond_with(ok(submitted))
        .mount(&server)
        .await;

    let requirement = client(&server).account().requirements().submit("ac_test_1", "req_test_1").await.unwrap();
    assert_eq!(requirement.status, "pending_review");
    assert_eq!(requirement.submitted_at.as_deref(), Some("2026-06-14T09:10:00.000Z"));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn update_sends_a_put_with_the_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/accounts/ac_test_1"))
        .respond_with(ok(updated_account()))
        .mount(&server)
        .await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("tier".into(), json!("gold"));
    let params = UpdateAccountParams::new()
        .name("Acme")
        .timezone(UpdateAccountParamsTimezone::AmericaNewYork)
        .metadata(metadata);
    client(&server).account().update("ac_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(
        body(&request),
        json!({ "name": "Acme", "timezone": "America/New_York", "metadata": { "tier": "gold" } })
    );
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/accounts/ac_test_1"))
        .respond_with(ok(json!({ "success": true })))
        .mount(&server)
        .await;

    client(&server).account().delete("ac_test_1").await.unwrap();
    let request = only_request(&server).await;
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn delete_of_a_live_account_is_a_permission_error() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/accounts/ac_live_1"))
        .respond_with(failure(403, "permission_error", "live_account", "Live accounts cannot be deleted"))
        .mount(&server)
        .await;

    let error = client(&server).account().delete("ac_live_1").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Permission);
    assert_eq!(error.status(), Some(403));
    assert_eq!(error.request_id(), Some("req_test_1"));
}

#[tokio::test]
async fn settings_retrieve_reads_every_setting() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/settings"))
        .respond_with(ok(settings()))
        .mount(&server)
        .await;

    let settings = client(&server).account().settings().retrieve("ac_test_1").await.unwrap();
    assert_eq!(settings.mode, AccountSettingsMode::Sandbox);
    assert_eq!(settings.settings.len(), 2);
    let ttl = &settings.settings[0];
    assert!(ttl.sensitive);
    assert_eq!(ttl.value, json!(600));
    assert_eq!(ttl.schema.max, Some(3600.0));
    assert_eq!(ttl.ceiling, None);
    assert_eq!(settings.settings[1].schema.options.as_deref(), Some(&["TRY".to_owned(), "USD".to_owned()][..]));
    assert_eq!(settings.settings[1].updated_at, None);
}

#[tokio::test]
async fn settings_update_sends_changes_and_expected_once() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/accounts/ac_test_1/settings"))
        .respond_with(ok(settings()))
        .mount(&server)
        .await;

    let mut changes = std::collections::BTreeMap::new();
    changes.insert("currencies.default".to_owned(), json!("USD"));
    changes.insert("payments.something".to_owned(), Value::Null);
    let mut expected = std::collections::BTreeMap::new();
    expected.insert("currencies.default".to_owned(), "2026-06-13T09:10:40.232Z".to_owned());
    let params = UpdateAccountSettingsParams::new(changes).expected(expected);
    client(&server).account().settings().update("ac_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(
        body(&request),
        json!({
            "changes": { "currencies.default": "USD", "payments.something": null },
            "expected": { "currencies.default": "2026-06-13T09:10:40.232Z" },
        })
    );
}

#[tokio::test]
async fn settings_update_is_not_retried() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).respond_with(ResponseTemplate::new(503)).mount(&server).await;

    let params = UpdateAccountSettingsParams::new(std::collections::BTreeMap::new());
    let error = client(&server).account().settings().update("ac_test_1", params).await.unwrap_err();
    assert_eq!(error.status(), Some(503));
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn settings_audit_returns_a_plain_list() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/settings/audit"))
        .respond_with(ok(json!([audit_entry()])))
        .mount(&server)
        .await;

    let params = ListSettingsAuditParams::new().key("currencies.default").limit(10).starting_after("aal_0");
    let entries = client(&server).account().settings().audit("ac_test_1", params).await.unwrap();
    assert_eq!(entries[0].action, AccountAuditLogAction::SettingsUpdated);
    assert_eq!(entries[0].actor_type, AccountAuditLogActorType::ApiKey);
    assert_eq!(entries[0].after, json!("USD"));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("key", "currencies.default"), ("limit", "10"), ("starting_after", "aal_0")]));
}

#[tokio::test]
async fn activity_list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/activity"))
        .respond_with(ok(json!({ "entries": [activity_event()], "next_cursor": "122" })))
        .mount(&server)
        .await;

    let params = ListAccountActivityParams::new()
        .actor_type(vec![
            ListAccountActivityParamsActorType::ApiKey,
            ListAccountActivityParamsActorType::PublishableKey,
        ])
        .action("payment_link.create")
        .from("2026-01-01T00:00:00Z")
        .limit(100);
    let page = client(&server).account().activity().list("ac_test_1", params).await.unwrap();
    assert_eq!(page.next_cursor.as_deref(), Some("122"));
    let event = &page.entries[0];
    assert_eq!(event.category, "CHANGE");
    assert_eq!(event.outcome, "SUCCESS");
    assert_eq!(event.description, "Payment link created");

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("action", "payment_link.create"),
            ("actor_type", "API_KEY"),
            ("actor_type", "PUBLISHABLE_KEY"),
            ("from", "2026-01-01T00:00:00Z"),
            ("limit", "100"),
        ])
    );
}

#[tokio::test]
async fn activity_retrieve_reads_one_event() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/activity/123"))
        .respond_with(ok(activity_event()))
        .mount(&server)
        .await;

    let event = client(&server).account().activity().retrieve("ac_test_1", "123").await.unwrap();
    assert_eq!(event.id, "123");
    assert_eq!(event.action, "payment_link.create");
    assert_eq!(event.severity, "INFO");
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = activity_event();
    newer["category"] = json!("COMPLIANCE");
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET"))
        .and(path("/v1/accounts/ac_test_1/activity/123"))
        .respond_with(ok(newer))
        .mount(&server)
        .await;
    let mut newer_account = account();
    newer_account["country"] = json!("DE");
    newer_account["new_field"] = json!(1);
    Mock::given(method("GET")).and(path("/v1/accounts/ac_test_1")).respond_with(ok(newer_account)).mount(&server).await;

    let event = client(&server).account().activity().retrieve("ac_test_1", "123").await.unwrap();
    assert_eq!(event.category, "COMPLIANCE");
    let account = client(&server).account().retrieve("ac_test_1").await.unwrap();
    assert_eq!(account.country, AccountCountry::Unknown("DE".into()));
}
