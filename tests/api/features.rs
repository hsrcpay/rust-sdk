use hsrcpay::features::{
    CreateFeature, FeatureAggregation, FeatureConfigKind, FeatureScope, FeatureStatus, FeatureType, ListFeatures,
    UpdateFeature,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, created, ok, only_request, page, query};

fn feature() -> Value {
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

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn create_sends_the_body_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/features")).respond_with(created(feature())).mount(&server).await;

    let params = CreateFeature::new("theme", "Theme", FeatureType::Config)
        .account_id("ac_test_1")
        .config_kind(FeatureConfigKind::String)
        .allowed_values([json!("light"), json!("dark")]);
    let feature = client(&server).features().create(params).await.unwrap();
    assert_eq!(feature.config_kind, Some(FeatureConfigKind::String));
    assert_eq!(feature.allowed_values.unwrap()[1], "dark");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "lookup_key": "theme",
            "name": "Theme",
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

    let params = ListFeatures::new().status(FeatureStatus::Archived).r#type(FeatureType::Config).page(1u32);
    let features = client(&server).features().list(params).await.unwrap();
    assert_eq!(features.data[0].lookup_key, "theme");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("page", "1"), ("status", "archived"), ("type", "config")]));
}

#[tokio::test]
async fn retrieve_reads_one_feature() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/features/feat_test_1")).respond_with(ok(feature())).mount(&server).await;

    let feature = client(&server).features().retrieve("feat_test_1").await.unwrap();
    assert_eq!(feature.r#type, FeatureType::Config);
    assert_eq!(feature.aggregation, FeatureAggregation::Priority);
    assert_eq!(feature.description, None);
    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
}

#[tokio::test]
async fn retrieve_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/features/feat_test_1")).respond_with(ok(feature())).mount(&server).await;

    client(&server).features().retrieve_with("feat_test_1", FeatureScope::new().account_id("ac_test_2")).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_2")]));
}

#[tokio::test]
async fn update_sends_the_patch() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).and(path("/v1/features/feat_test_1")).respond_with(ok(feature())).mount(&server).await;

    let params = UpdateFeature::new()
        .account_id("ac_test_1")
        .name("Color theme")
        .description(None)
        .aggregation(FeatureAggregation::Priority);
    let feature = client(&server).features().update("feat_test_1", params).await.unwrap();
    assert_eq!(feature.id, "feat_test_1");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(body(&request), json!({ "name": "Color theme", "description": null, "aggregation": "priority" }));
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

    let feature = client(&server).features().archive("feat_test_1").await.unwrap();
    assert_eq!(feature.status, FeatureStatus::Archived);
    let request = only_request(&server).await;
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn archive_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/features/feat_test_1/archive"))
        .respond_with(ok(feature()))
        .mount(&server)
        .await;

    client(&server).features().archive_with("feat_test_1", FeatureScope::new().account_id("ac_test_2")).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_2")]));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = feature();
    newer["type"] = json!("seat_pool");
    newer["aggregation"] = json!("avg");
    newer["config_kind"] = json!("json");
    newer["a_new_field"] = json!("x");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let feature = client(&server).features().retrieve("feat_test_1").await.unwrap();
    assert_eq!(feature.r#type, FeatureType::Unknown("seat_pool".into()));
    assert_eq!(feature.aggregation.as_str(), "avg");
    assert_eq!(feature.config_kind.unwrap().as_str(), "json");
}
