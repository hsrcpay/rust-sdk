use hsrcpay::Currency;
use hsrcpay::prices::{
    CreatePrice, CustomUnitAmountInput, ListPrices, ListProductPrices, PriceInterval, PriceStatus, PriceTierInput,
    PriceType, TaxBehavior, TiersMode, TransformQuantityInput, TransformQuantityRound, UpdatePrice, UsageType,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, created, ok, only_request, page, query};

pub fn price() -> Value {
    json!({
        "object": "price",
        "id": "price_test_1",
        "product_id": "prod_test_1",
        "lookup_key": "pro_monthly",
        "name": "Pro monthly",
        "description": null,
        "status": "active",
        "active": true,
        "type": "recurring",
        "interval": "month",
        "interval_count": 1,
        "recurring": { "interval": "month", "interval_count": 1, "usage_type": "licensed", "trial_period_days": 14 },
        "amount": 29900,
        "currency": "TRY",
        "tax_behavior": "exclude",
        "billing_scheme": "per_unit",
        "usage_type": "licensed",
        "meter_id": null,
        "tiers_mode": null,
        "tiers": null,
        "custom_unit_amount": null,
        "transform_quantity": null,
        "trial_period_days": 14,
        "metadata": { "plan": "pro" },
        "archived_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn tiered_price() -> Value {
    let mut price = price();
    price["type"] = json!("one_time");
    price["interval"] = Value::Null;
    price["recurring"] = Value::Null;
    price["amount"] = json!(0);
    price["billing_scheme"] = json!("tiered");
    price["tiers_mode"] = json!("graduated");
    price["tiers"] = json!([
        { "up_to": 10, "unit_amount": 500, "flat_amount": null },
        { "up_to": null, "unit_amount": 400, "flat_amount": 1000 },
    ]);
    price["custom_unit_amount"] = json!({ "minimum": 100, "maximum": null, "preset": 500 });
    price["transform_quantity"] = json!({ "divide_by": 5, "round": "up" });
    price
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn list_sends_the_filters_and_joins_lookup_keys() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/prices"))
        .respond_with(page(vec![price(), tiered_price()]))
        .mount(&server)
        .await;

    let params = ListPrices::new()
        .lookup_keys(["pro_monthly".to_owned(), "pro_yearly".to_owned()])
        .product_id("prod_test_1")
        .r#type(PriceType::Recurring)
        .currency(Currency::Try)
        .limit(5u32);
    let prices = client(&server).prices().list(params).await.unwrap();
    assert_eq!(prices.data.len(), 2);
    let tiered = &prices.data[1];
    assert_eq!(tiered.tiers_mode, Some(TiersMode::Graduated));
    let tiers = tiered.tiers.as_ref().unwrap();
    assert_eq!(tiers[1].up_to, None);
    assert_eq!(tiers[1].flat_amount, Some(1000));
    assert_eq!(tiered.custom_unit_amount.as_ref().unwrap().preset, Some(500));
    assert_eq!(tiered.transform_quantity.as_ref().unwrap().round, TransformQuantityRound::Up);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("currency", "TRY"),
            ("limit", "5"),
            ("lookup_keys", "pro_monthly,pro_yearly"),
            ("product_id", "prod_test_1"),
            ("type", "recurring"),
        ])
    );
}

#[tokio::test]
async fn retrieve_reads_one_price() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/prices/price_test_1")).respond_with(ok(price())).mount(&server).await;

    let price = client(&server).prices().retrieve("price_test_1").await.unwrap();
    assert_eq!(price.amount, 29900);
    assert_eq!(price.currency, Currency::Try);
    assert_eq!(price.interval, Some(PriceInterval::Month));
    let recurring = price.recurring.unwrap();
    assert_eq!(recurring.usage_type, UsageType::Licensed);
    assert_eq!(recurring.trial_period_days, Some(14));
    assert_eq!(price.description, None);
    assert_eq!(price.metadata["plan"], "pro");
}

#[tokio::test]
async fn product_prices_list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/products/prod_test_1/prices"))
        .respond_with(page(vec![price()]))
        .mount(&server)
        .await;

    let params = ListProductPrices::new().status(PriceStatus::Active).page(2u32);
    let prices = client(&server).products().prices().list("prod_test_1", params).await.unwrap();
    assert_eq!(prices.data[0].id, "price_test_1");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("page", "2"), ("status", "active")]));
}

#[tokio::test]
async fn product_prices_create_sends_the_draft() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/products/prod_test_1/prices"))
        .respond_with(created(tiered_price()))
        .mount(&server)
        .await;

    let params = CreatePrice::new(PriceType::OneTime, Currency::Try)
        .amount(0i64)
        .tiers_mode(TiersMode::Graduated)
        .tiers([
            PriceTierInput::new(10i64).unit_amount(500i64),
            PriceTierInput::new(None).unit_amount(400i64).flat_amount(1000i64),
        ])
        .custom_unit_amount(CustomUnitAmountInput::new().minimum(100i64))
        .transform_quantity(TransformQuantityInput::new(5i64, TransformQuantityRound::Up))
        .set_as_default(true);
    let price = client(&server).products().prices().create("prod_test_1", params).await.unwrap();
    assert_eq!(price.r#type, PriceType::OneTime);

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({
            "type": "one_time",
            "currency": "TRY",
            "amount": 0,
            "tiers_mode": "graduated",
            "tiers": [{ "up_to": 10, "unit_amount": 500 }, { "up_to": null, "unit_amount": 400, "flat_amount": 1000 }],
            "custom_unit_amount": { "minimum": 100 },
            "transform_quantity": { "divide_by": 5, "round": "up" },
            "set_as_default": true,
        })
    );
}

#[tokio::test]
async fn product_prices_retrieve_reads_one_price() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/products/prod_test_1/prices/price_test_1"))
        .respond_with(ok(price()))
        .mount(&server)
        .await;

    let price = client(&server).products().prices().retrieve("prod_test_1", "price_test_1").await.unwrap();
    assert_eq!(price.product_id, "prod_test_1");
    assert!(price.active);
}

#[tokio::test]
async fn product_prices_update_sends_the_changes() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/products/prod_test_1/prices/price_test_1"))
        .respond_with(ok(price()))
        .mount(&server)
        .await;

    let params = UpdatePrice::new().name("Pro").description(None).tax_behavior(TaxBehavior::Exclude);
    let price = client(&server).products().prices().update("prod_test_1", "price_test_1", params).await.unwrap();
    assert_eq!(price.tax_behavior, TaxBehavior::Exclude);

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "name": "Pro", "description": null, "tax_behavior": "exclude" }));
}

#[tokio::test]
async fn product_prices_update_reports_an_immutable_field() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(
            wiremock::ResponseTemplate::new(400)
                .set_body_json(json!({ "code": "immutable_field", "field": "meter_id" })),
        )
        .mount(&server)
        .await;

    let error = client(&server)
        .products()
        .prices()
        .update("prod_test_1", "price_test_1", UpdatePrice::new().meter_id(Some("mtr_2".to_owned())))
        .await
        .unwrap_err();
    let hsrcpay::Error::Api(api) = error else {
        panic!("expected an API error");
    };
    assert_eq!(api.error_code.as_deref(), Some("immutable_field"));
    assert_eq!(api.details, Some(json!({ "field": "meter_id" })));
}

#[tokio::test]
async fn product_prices_update_status_sends_the_status() {
    let server = MockServer::start().await;
    let mut archived = price();
    archived["status"] = json!("archived");
    archived["active"] = json!(false);
    archived["archived_at"] = json!("2026-06-14T00:00:00.000Z");
    Mock::given(method("POST"))
        .and(path("/v1/products/prod_test_1/prices/price_test_1/status"))
        .respond_with(ok(archived))
        .mount(&server)
        .await;

    let price = client(&server)
        .products()
        .prices()
        .update_status("prod_test_1", "price_test_1", PriceStatus::Archived)
        .await
        .unwrap();
    assert_eq!(price.status, PriceStatus::Archived);
    assert!(price.archived_at.is_some());

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "status": "archived" }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = price();
    newer["status"] = json!("scheduled");
    newer["interval"] = json!("quarter");
    newer["tax_behavior"] = json!("inferred");
    newer["recurring"]["interval"] = json!("quarter");
    newer["recurring"]["new"] = json!(true);
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let price = client(&server).prices().retrieve("price_test_1").await.unwrap();
    assert_eq!(price.status, PriceStatus::Unknown("scheduled".into()));
    assert_eq!(price.interval.unwrap().as_str(), "quarter");
    assert_eq!(price.tax_behavior.as_str(), "inferred");
}
