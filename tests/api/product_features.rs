use hsrcpay::entitlements::{
    CreateEntitlementGrantParamsValue, CreateEntitlementGrantParamsValueBoolean,
    CreateEntitlementGrantParamsValueCapacity, CreateEntitlementGrantParamsValueCapacityLimit,
    CreateEntitlementGrantParamsValueConfig, CreateEntitlementGrantParamsValueConfigValue,
    CreateEntitlementGrantParamsValueCredit, CreateEntitlementGrantParamsValueCreditRollover,
    CreateEntitlementGrantParamsValueMetered, CreateEntitlementGrantParamsValueMeteredLimit,
    CreateEntitlementGrantParamsValueRate, ResolvedEntitlementEffective, ResolvedEntitlementEffectiveCapacityLimit,
    ResolvedEntitlementEffectiveConfigValue, ResolvedEntitlementEffectiveCreditGrant,
    ResolvedEntitlementEffectiveMeteredOnExceed, ResolvedEntitlementEffectiveMeteredPeriod,
    ResolvedEntitlementEffectiveRateWindow,
};
use hsrcpay::product_features::{ListProductFeaturesParams, RemoveProductFeatureParams, SetProductFeatureParams};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, idempotency_key, ok, only_request, pairs, query, requests};

fn product_feature(price_id: Value, value: Value) -> Value {
    json!({
        "id": "pf_test_1",
        "account_id": "ac_test_1",
        "product_id": "prod_test_1",
        "price_id": price_id,
        "feature_id": "feat_test_1",
        "value": value,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

#[tokio::test]
async fn list_reads_every_value_kind() {
    let server = MockServer::start().await;
    let rows = vec![
        product_feature(Value::Null, json!({ "type": "boolean" })),
        product_feature(Value::Null, json!({ "type": "config", "value": ["a", "b"] })),
        product_feature(json!("price_test_1"), json!({ "type": "capacity", "limit": "unlimited", "per_unit": true })),
        product_feature(
            Value::Null,
            json!({ "type": "metered", "limit": "unlimited", "period": "month", "on_exceed": "bill",
                    "overage_price_id": "price_test_2", "warn_at": ["800", "900"] }),
        ),
        product_feature(Value::Null, json!({ "type": "rate", "limit": 100, "window": "minute", "burst": 20 })),
        product_feature(
            Value::Null,
            json!({ "type": "credit", "amount": "50", "grant": "per_period", "period": "month",
                    "rollover": { "enabled": true, "max": "100" }, "expires_after_days": 90 }),
        ),
    ];
    Mock::given(method("GET"))
        .and(path("/v1/products/prod_test_1/features"))
        .respond_with(ok(Value::Array(rows)))
        .mount(&server)
        .await;

    let rows = client(&server)
        .products()
        .features()
        .list("prod_test_1", ListProductFeaturesParams::new().account_id("ac_test_1"))
        .await
        .unwrap();
    assert_eq!(rows.len(), 6);
    assert!(matches!(rows[0].value, ResolvedEntitlementEffective::Boolean(_)));
    assert_eq!(rows[0].price_id, None);
    let ResolvedEntitlementEffective::Config(config) = &rows[1].value else { panic!("config") };
    assert_eq!(config.value, ResolvedEntitlementEffectiveConfigValue::List(vec!["a".into(), "b".into()]));
    let ResolvedEntitlementEffective::Capacity(capacity) = &rows[2].value else { panic!("capacity") };
    assert_eq!(capacity.limit, ResolvedEntitlementEffectiveCapacityLimit::Variant("unlimited".into()));
    assert_eq!(capacity.per_unit, Some(true));
    assert_eq!(rows[2].price_id.as_deref(), Some("price_test_1"));
    let ResolvedEntitlementEffective::Metered(metered) = &rows[3].value else { panic!("metered") };
    assert_eq!(metered.period, ResolvedEntitlementEffectiveMeteredPeriod::Month);
    assert_eq!(metered.on_exceed, ResolvedEntitlementEffectiveMeteredOnExceed::Bill);
    assert_eq!(metered.warn_at.as_deref(), Some(&["800".to_owned(), "900".to_owned()][..]));
    let ResolvedEntitlementEffective::Rate(rate) = &rows[4].value else { panic!("rate") };
    assert_eq!((rate.limit, rate.burst), (100, Some(20)));
    assert_eq!(rate.window, ResolvedEntitlementEffectiveRateWindow::Minute);
    let ResolvedEntitlementEffective::Credit(credit) = &rows[5].value else { panic!("credit") };
    assert_eq!(credit.grant, ResolvedEntitlementEffectiveCreditGrant::PerPeriod);
    assert_eq!(credit.rollover.as_ref().unwrap().max.as_deref(), Some("100"));
    assert_eq!(credit.expires_after_days, Some(90));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn set_sends_a_put_with_the_value_and_the_price() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/products/prod_test_1/features/feat_test_1"))
        .respond_with(ok(product_feature(json!("price_test_1"), json!({ "type": "capacity", "limit": 5 }))))
        .mount(&server)
        .await;

    let value = CreateEntitlementGrantParamsValue::Capacity(CreateEntitlementGrantParamsValueCapacity::new(
        CreateEntitlementGrantParamsValueCapacityLimit::Integer(5),
    ));
    let params = SetProductFeatureParams::new(value).account_id("ac_test_1").price_id(Some("price_test_1".to_owned()));
    let row = client(&server).products().features().set("prod_test_1", "feat_test_1", params).await.unwrap();
    let ResolvedEntitlementEffective::Capacity(capacity) = row.value else { panic!("capacity") };
    assert_eq!(capacity.limit, ResolvedEntitlementEffectiveCapacityLimit::Integer(5));

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None, "a PUT needs no idempotency key");
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(body(&request), json!({ "value": { "type": "capacity", "limit": 5 }, "price_id": "price_test_1" }));
}

#[tokio::test]
async fn set_is_retried_because_a_put_is_safe_to_repeat() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(503)).up_to_n_times(1).mount(&server).await;
    Mock::given(method("PUT"))
        .respond_with(ok(product_feature(Value::Null, json!({ "type": "boolean" }))))
        .mount(&server)
        .await;

    let value = CreateEntitlementGrantParamsValue::Boolean(CreateEntitlementGrantParamsValueBoolean::new());
    client(&server)
        .products()
        .features()
        .set("prod_test_1", "feat_test_1", SetProductFeatureParams::new(value))
        .await
        .unwrap();
    assert_eq!(requests(&server).await.len(), 2);
}

#[test]
fn entitlement_values_serialize_with_their_tag() {
    use CreateEntitlementGrantParamsValue as V;
    let cases = [
        (V::Boolean(CreateEntitlementGrantParamsValueBoolean::new()), json!({ "type": "boolean" })),
        (
            V::Config(CreateEntitlementGrantParamsValueConfig::new(
                CreateEntitlementGrantParamsValueConfigValue::String("dark".into()),
            )),
            json!({ "type": "config", "value": "dark" }),
        ),
        (
            V::Capacity(
                CreateEntitlementGrantParamsValueCapacity::new(
                    CreateEntitlementGrantParamsValueCapacityLimit::Variant("unlimited".into()),
                )
                .per_unit(true),
            ),
            json!({ "type": "capacity", "limit": "unlimited", "per_unit": true }),
        ),
        (
            V::Metered(
                CreateEntitlementGrantParamsValueMetered::new(
                    CreateEntitlementGrantParamsValueMeteredLimit::Variant("1000".into()),
                    ResolvedEntitlementEffectiveMeteredPeriod::Month,
                    ResolvedEntitlementEffectiveMeteredOnExceed::Block,
                )
                .warn_at(vec!["800".to_owned()]),
            ),
            json!({ "type": "metered", "limit": "1000", "period": "month", "on_exceed": "block", "warn_at": ["800"] }),
        ),
        (
            V::Rate(
                CreateEntitlementGrantParamsValueRate::new(10, ResolvedEntitlementEffectiveRateWindow::Second).burst(5),
            ),
            json!({ "type": "rate", "limit": 10, "window": "second", "burst": 5 }),
        ),
        (
            V::Credit(
                CreateEntitlementGrantParamsValueCredit::new("25.5", ResolvedEntitlementEffectiveCreditGrant::Once)
                    .rollover(CreateEntitlementGrantParamsValueCreditRollover::new(false))
                    .expires_after_days(30),
            ),
            json!({ "type": "credit", "amount": "25.5", "grant": "once",
                    "rollover": { "enabled": false }, "expires_after_days": 30 }),
        ),
    ];
    for (value, expected) in cases {
        assert_eq!(serde_json::to_value(&value).unwrap(), expected);
        let read: ResolvedEntitlementEffective = serde_json::from_value(expected.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), expected, "a read value can be sent back unchanged");
    }
}

#[tokio::test]
async fn remove_sends_the_price_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/products/prod_test_1/features/feat_test_1"))
        .respond_with(ok(Value::Null))
        .mount(&server)
        .await;

    client(&server)
        .products()
        .features()
        .remove("prod_test_1", "feat_test_1", RemoveProductFeatureParams::new().price_id("price_test_1"))
        .await
        .unwrap();
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("price_id", "price_test_1")]));
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = product_feature(Value::Null, json!({ "type": "quota", "limit": 3, "scope": "team" }));
    newer["a_new_field"] = json!(true);
    let metered = product_feature(
        Value::Null,
        json!({ "type": "metered", "limit": "unlimited", "period": "quarter", "on_exceed": "throttle", "new": 1 }),
    );
    Mock::given(method("GET")).respond_with(ok(json!([newer, metered]))).mount(&server).await;

    let rows =
        client(&server).products().features().list("prod_test_1", ListProductFeaturesParams::new()).await.unwrap();
    assert_eq!(rows[0].value, ResolvedEntitlementEffective::Unknown);
    let ResolvedEntitlementEffective::Metered(metered) = &rows[1].value else { panic!("metered") };
    assert_eq!(metered.period.as_str(), "quarter");
    assert_eq!(metered.on_exceed, ResolvedEntitlementEffectiveMeteredOnExceed::Unknown("throttle".into()));
}
