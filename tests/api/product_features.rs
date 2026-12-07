use hsrcpay::features::{
    CapacityEntitlement, ConfigEntitlement, CreditEntitlement, CreditGrant, CreditRollover, EntitlementPeriod,
    EntitlementValue, Limit, MeteredEntitlement, MeteredOnExceed, RateEntitlement, RateWindow,
};
use hsrcpay::product_features::{ListProductFeatures, RemoveProductFeature, SetProductFeature};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, ok, only_request, query};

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

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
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
            json!({ "type": "metered", "limit": "1000.5", "period": "month", "on_exceed": "bill",
                    "overage_price_id": "price_test_2", "warn_at": ["800"] }),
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
        .list("prod_test_1", ListProductFeatures::new().account_id("ac_test_1"))
        .await
        .unwrap();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].value, EntitlementValue::Boolean);
    assert_eq!(rows[0].price_id, None);
    let EntitlementValue::Config(config) = &rows[1].value else { panic!("config") };
    assert_eq!(config.value, json!(["a", "b"]));
    let EntitlementValue::Capacity(capacity) = &rows[2].value else { panic!("capacity") };
    assert_eq!(capacity.limit, Limit::Unlimited);
    assert_eq!(rows[2].price_id.as_deref(), Some("price_test_1"));
    let EntitlementValue::Metered(metered) = &rows[3].value else { panic!("metered") };
    assert_eq!(metered.on_exceed, MeteredOnExceed::Bill);
    assert_eq!(metered.warn_at, Some(vec!["800".to_owned()]));
    let EntitlementValue::Rate(rate) = &rows[4].value else { panic!("rate") };
    assert_eq!((rate.limit, rate.burst), (100, Some(20)));
    let EntitlementValue::Credit(credit) = &rows[5].value else { panic!("credit") };
    assert_eq!(credit.grant, CreditGrant::PerPeriod);
    assert_eq!(credit.rollover.as_ref().unwrap().max.as_deref(), Some("100"));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn set_sends_the_value_and_the_price() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/products/prod_test_1/features/feat_test_1"))
        .respond_with(ok(product_feature(json!("price_test_1"), json!({ "type": "capacity", "limit": 5 }))))
        .mount(&server)
        .await;

    let params = SetProductFeature::new(EntitlementValue::Capacity(CapacityEntitlement::new(5u64)))
        .account_id("ac_test_1")
        .price_id(Some("price_test_1".to_owned()));
    let row = client(&server).products().features().set("prod_test_1", "feat_test_1", params).await.unwrap();
    let EntitlementValue::Capacity(capacity) = row.value else { panic!("capacity") };
    assert_eq!(capacity.limit, Limit::Count(5));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(body(&request), json!({ "value": { "type": "capacity", "limit": 5 }, "price_id": "price_test_1" }));
}

#[test]
fn entitlement_values_serialize_with_their_tag() {
    let cases = [
        (EntitlementValue::Boolean, json!({ "type": "boolean" })),
        (EntitlementValue::Config(ConfigEntitlement::new("dark")), json!({ "type": "config", "value": "dark" })),
        (
            EntitlementValue::Capacity(CapacityEntitlement::new(Limit::Unlimited).per_unit(true)),
            json!({ "type": "capacity", "limit": "unlimited", "per_unit": true }),
        ),
        (
            EntitlementValue::Metered(
                MeteredEntitlement::new("1000", EntitlementPeriod::Month, MeteredOnExceed::Block)
                    .warn_at(["800".to_owned()]),
            ),
            json!({ "type": "metered", "limit": "1000", "period": "month", "on_exceed": "block", "warn_at": ["800"] }),
        ),
        (
            EntitlementValue::Rate(RateEntitlement::new(10, RateWindow::Second).burst(5)),
            json!({ "type": "rate", "limit": 10, "window": "second", "burst": 5 }),
        ),
        (
            EntitlementValue::Credit(
                CreditEntitlement::new("25.5", CreditGrant::Once)
                    .rollover(CreditRollover::new(false))
                    .expires_after_days(30),
            ),
            json!({ "type": "credit", "amount": "25.5", "grant": "once",
                    "rollover": { "enabled": false }, "expires_after_days": 30 }),
        ),
    ];
    for (value, expected) in cases {
        assert_eq!(serde_json::to_value(&value).unwrap(), expected);
        assert_eq!(serde_json::from_value::<EntitlementValue>(expected).unwrap(), value);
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
        .remove("prod_test_1", "feat_test_1", RemoveProductFeature::new().price_id("price_test_1"))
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

    let rows = client(&server).products().features().list("prod_test_1", ListProductFeatures::new()).await.unwrap();
    assert_eq!(rows[0].value, EntitlementValue::Unknown(json!({ "type": "quota", "limit": 3, "scope": "team" })));
    let EntitlementValue::Metered(metered) = &rows[1].value else { panic!("metered") };
    assert_eq!(metered.period.as_str(), "quarter");
    assert_eq!(metered.on_exceed, MeteredOnExceed::Unknown("throttle".into()));
}
