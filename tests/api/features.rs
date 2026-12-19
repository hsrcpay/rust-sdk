use hsrcpay::entitlements::{
    ResolvedEntitlementFeatureAggregation, ResolvedEntitlementFeatureAllowedValues,
    ResolvedEntitlementFeatureConfigKind, ResolvedEntitlementFeatureType,
};
use hsrcpay::features::{
    ArchiveFeatureParams, CreateFeatureParams, CreateFeatureParamsAllowedValues, ListFeaturesParams,
    RetrieveFeatureParams, UpdateFeatureParams,
};
use hsrcpay::routing_policy::RoutingPolicyVersionStatus;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
};

pub fn feature() -> Value {
    json!({
        "id": "feat_test_1",
        "account_id": "ac_test_1",
        "lookup_key": "theme",
        "name": "Theme",
        "description": null,
        "type": "config",
        "aggregation": "priority",
        "config_kind": "string",
        "allowed_values": ["light", "dark"],
        "unit_label": null,
        "meter_id": null,
        "status": "active",
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

#[tokio::test]
async fn create_sends_the_body_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/features")).respond_with(created(feature())).mount(&server).await;

    let params = CreateFeatureParams::new("theme", "Theme", ResolvedEntitlementFeatureType::Config)
        .account_id("ac_test_1")
        .config_kind(Some(ResolvedEntitlementFeatureConfigKind::String))
        .allowed_values(Some(vec![
            CreateFeatureParamsAllowedValues::String("light".into()),
            CreateFeatureParamsAllowedValues::String("dark".into()),
        ]))
        .description(None);
    let feature = client(&server).features().create(params).await.unwrap();
    assert_eq!(feature.config_kind, Some(ResolvedEntitlementFeatureConfigKind::String));
    assert_eq!(feature.allowed_values.unwrap()[1], ResolvedEntitlementFeatureAllowedValues::String("dark".into()));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "lookup_key": "theme",
            "name": "Theme",
            "description": null,
            "type": "config",
            "config_kind": "string",
            "allowed_values": ["light", "dark"],
        })
    );
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/features")).respond_with(page(vec![feature()])).mount(&server).await;

    let params = ListFeaturesParams::new()
        .r#type(ResolvedEntitlementFeatureType::Config)
        .status(RoutingPolicyVersionStatus::Active)
        .lookup_key("theme");
    let features = client(&server).features().list(params).await.unwrap();
    assert_eq!(features.data[0].lookup_key, "theme");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("lookup_key", "theme"), ("status", "active"), ("type", "config")]));
}

#[tokio::test]
async fn retrieve_reads_one_feature() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/features/feat_test_1")).respond_with(ok(feature())).mount(&server).await;

    let feature = client(&server).features().retrieve("feat_test_1", RetrieveFeatureParams::new()).await.unwrap();
    assert_eq!(feature.r#type, ResolvedEntitlementFeatureType::Config);
    assert_eq!(feature.aggregation, ResolvedEntitlementFeatureAggregation::Priority);
    assert_eq!(feature.status, RoutingPolicyVersionStatus::Active);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(feature())).mount(&server).await;

    let params = RetrieveFeatureParams::new().account_id("ac_test_1");
    client(&server).features().retrieve("feat_test_1", params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn update_sends_the_patch_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).and(path("/v1/features/feat_test_1")).respond_with(ok(feature())).mount(&server).await;

    let params = UpdateFeatureParams::new()
        .account_id("ac_test_1")
        .name("Color theme")
        .description(None)
        .aggregation(ResolvedEntitlementFeatureAggregation::Any);
    client(&server).features().update("feat_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(body(&request), json!({ "name": "Color theme", "description": null, "aggregation": "any" }));
}

#[tokio::test]
async fn archive_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut archived = feature();
    archived["status"] = json!("archived");
    Mock::given(method("POST"))
        .and(path("/v1/features/feat_test_1/archive"))
        .respond_with(ok(archived))
        .mount(&server)
        .await;

    let params = ArchiveFeatureParams::new().account_id("ac_test_1");
    let feature = client(&server).features().archive("feat_test_1", params).await.unwrap();
    assert_eq!(feature.status, RoutingPolicyVersionStatus::Archived);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = feature();
    newer["type"] = json!("seat_pool");
    newer["aggregation"] = json!("median");
    newer["status"] = json!("draft");
    newer["a_new_field"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let feature = client(&server).features().retrieve("feat_test_1", RetrieveFeatureParams::new()).await.unwrap();
    assert_eq!(feature.r#type, ResolvedEntitlementFeatureType::Unknown("seat_pool".into()));
    assert_eq!(feature.aggregation, ResolvedEntitlementFeatureAggregation::Unknown("median".into()));
    assert_eq!(feature.status, RoutingPolicyVersionStatus::Unknown("draft".into()));
}
