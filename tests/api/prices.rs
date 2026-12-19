use hsrcpay::payments::ListPaymentsParamsStatus;
use hsrcpay::prices::{
    CreatePriceParams, ListPricesParams, ListProductPricesParams, UpdatePriceParams, UpdatePriceStatusParams,
};
use hsrcpay::products::{
    CreateProductParamsDefaultPriceDataCurrency, CreateProductParamsDefaultPriceDataCurrencyCustomUnitAmount,
    CreateProductParamsDefaultPriceDataCurrencyTier, CreateProductParamsDefaultPriceDataTransformQuantity,
    ProductDefaultPriceBillingScheme, ProductDefaultPriceCurrencyTaxBehavior, ProductDefaultPriceInterval,
    ProductDefaultPriceRecurringUsageType, ProductDefaultPriceTiersMode, ProductDefaultPriceTransformQuantityRound,
    ProductDefaultPriceType, ProductStatus,
};
use hsrcpay::{Currency, ErrorKind};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
};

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
        "default_currency": "TRY",
        "currencies": [
            { "currency": "TRY", "amount": 29900, "tax_behavior": "exclude", "tiers": null, "custom_unit_amount": null },
            { "currency": "USD", "amount": 999, "tax_behavior": "include", "tiers": null, "custom_unit_amount": null },
        ],
        "billing_scheme": "per_unit",
        "usage_type": "licensed",
        "meter_id": null,
        "tiers_mode": null,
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
    price["billing_scheme"] = json!("tiered");
    price["tiers_mode"] = json!("graduated");
    price["currencies"] = json!([{
        "currency": "TRY",
        "amount": 0,
        "tax_behavior": "unspecified",
        "tiers": [
            { "up_to": 10, "unit_amount": 500, "flat_amount": null },
            { "up_to": null, "unit_amount": 400, "flat_amount": 1000 },
        ],
        "custom_unit_amount": { "minimum": 100, "maximum": null, "preset": 500 },
    }]);
    price["transform_quantity"] = json!({ "divide_by": 5, "round": "up" });
    price
}

#[tokio::test]
async fn list_sends_the_filters_and_repeats_lookup_keys() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/prices"))
        .respond_with(page(vec![price(), tiered_price()]))
        .mount(&server)
        .await;

    let params = ListPricesParams::new()
        .lookup_keys(ListPaymentsParamsStatus::List(vec!["pro_monthly".into(), "pro_yearly".into()]))
        .product_id("prod_test_1")
        .r#type(ProductDefaultPriceType::Recurring)
        .currency(Currency::Try)
        .limit(5);
    let prices = client(&server).prices().list(params).await.unwrap();
    assert_eq!(prices.data.len(), 2);
    let tiered = &prices.data[1];
    assert_eq!(tiered.tiers_mode, Some(ProductDefaultPriceTiersMode::Graduated));
    assert_eq!(tiered.billing_scheme, ProductDefaultPriceBillingScheme::Tiered);
    let currency = &tiered.currencies[0];
    let tiers = currency.tiers.as_ref().unwrap();
    assert_eq!(tiers[1].up_to, None);
    assert_eq!(tiers[1].flat_amount, Some(1000.0));
    assert_eq!(currency.custom_unit_amount.as_ref().unwrap().preset, Some(500.0));
    assert_eq!(tiered.transform_quantity.as_ref().unwrap().round, ProductDefaultPriceTransformQuantityRound::Up);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("currency", "TRY"),
            ("limit", "5"),
            ("lookup_keys", "pro_monthly"),
            ("lookup_keys", "pro_yearly"),
            ("product_id", "prod_test_1"),
            ("type", "recurring"),
        ])
    );
}

#[tokio::test]
async fn retrieve_reads_one_price_in_every_currency() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/prices/price_test_1")).respond_with(ok(price())).mount(&server).await;

    let price = client(&server).prices().retrieve("price_test_1").await.unwrap();
    assert_eq!(price.default_currency, Currency::Try);
    assert_eq!(price.currencies[0].amount, 29900.0);
    assert_eq!(price.currencies[0].tax_behavior, ProductDefaultPriceCurrencyTaxBehavior::Exclude);
    assert_eq!(price.currencies[1].currency, Currency::Usd);
    assert_eq!(price.interval, Some(ProductDefaultPriceInterval::Month));
    let recurring = price.recurring.unwrap();
    assert_eq!(recurring.usage_type, ProductDefaultPriceRecurringUsageType::Licensed);
    assert_eq!(recurring.trial_period_days, Some(14.0));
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

    let params = ListProductPricesParams::new().status(ProductStatus::Active).page(2);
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

    let currency = CreateProductParamsDefaultPriceDataCurrency::new(Currency::Try)
        .amount(0)
        .tiers(Some(vec![
            CreateProductParamsDefaultPriceDataCurrencyTier::new(Some(10)).unit_amount(Some(500)),
            CreateProductParamsDefaultPriceDataCurrencyTier::new(None).unit_amount(Some(400)).flat_amount(Some(1000)),
        ]))
        .custom_unit_amount(Some(
            CreateProductParamsDefaultPriceDataCurrencyCustomUnitAmount::new().minimum(Some(100)),
        ));
    let params = CreatePriceParams::new(ProductDefaultPriceType::OneTime, vec![currency])
        .billing_scheme(ProductDefaultPriceBillingScheme::Tiered)
        .tiers_mode(Some(ProductDefaultPriceTiersMode::Graduated))
        .transform_quantity(Some(CreateProductParamsDefaultPriceDataTransformQuantity::new(
            5,
            ProductDefaultPriceTransformQuantityRound::Up,
        )))
        .set_as_default(true);
    let price = client(&server).products().prices().create("prod_test_1", params).await.unwrap();
    assert_eq!(price.r#type, ProductDefaultPriceType::OneTime);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({
            "type": "one_time",
            "currencies": [{
                "currency": "TRY",
                "amount": 0,
                "tiers": [
                    { "up_to": 10, "unit_amount": 500 },
                    { "up_to": null, "unit_amount": 400, "flat_amount": 1000 },
                ],
                "custom_unit_amount": { "minimum": 100 },
            }],
            "billing_scheme": "tiered",
            "tiers_mode": "graduated",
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
async fn product_prices_update_sends_a_put_with_the_changes() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/products/prod_test_1/prices/price_test_1"))
        .respond_with(ok(price()))
        .mount(&server)
        .await;

    let currencies = vec![
        CreateProductParamsDefaultPriceDataCurrency::new(Currency::Try)
            .amount(31900)
            .tax_behavior(ProductDefaultPriceCurrencyTaxBehavior::Exclude),
    ];
    let params = UpdatePriceParams::new().name("Pro").description(None).currencies(currencies);
    client(&server).products().prices().update("prod_test_1", "price_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(
        body(&request),
        json!({
            "name": "Pro",
            "description": null,
            "currencies": [{ "currency": "TRY", "amount": 31900, "tax_behavior": "exclude" }],
        })
    );
}

#[tokio::test]
async fn product_prices_update_reports_an_immutable_field() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {
                "type": "invalid_request_error", "code": "immutable_field", "message": "meter_id cannot change",
                "param": "meter_id",
            },
        })))
        .mount(&server)
        .await;

    let error = client(&server)
        .products()
        .prices()
        .update("prod_test_1", "price_test_1", UpdatePriceParams::new().meter_id(Some("mtr_2".to_owned())))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.error_code(), Some("immutable_field"));
    assert_eq!(error.as_api().unwrap().param.as_deref(), Some("meter_id"));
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
        .update_status("prod_test_1", "price_test_1", UpdatePriceStatusParams::new(ProductStatus::Archived))
        .await
        .unwrap();
    assert_eq!(price.status, ProductStatus::Archived);
    assert!(price.archived_at.is_some());

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "status": "archived" }));
}

#[tokio::test]
async fn product_prices_delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/products/prod_test_1/prices/price_test_1"))
        .respond_with(ok(json!({ "success": true })))
        .mount(&server)
        .await;

    let result = client(&server).products().prices().delete("prod_test_1", "price_test_1").await.unwrap();
    assert!(result.success);
    assert!(only_request(&server).await.body.is_empty());
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = price();
    newer["status"] = json!("scheduled");
    newer["interval"] = json!("quarter");
    newer["currencies"][0]["tax_behavior"] = json!("inferred");
    newer["recurring"]["interval"] = json!("quarter");
    newer["recurring"]["new"] = json!(true);
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let price = client(&server).prices().retrieve("price_test_1").await.unwrap();
    assert_eq!(price.status, ProductStatus::Unknown("scheduled".into()));
    assert_eq!(price.interval.unwrap().as_str(), "quarter");
    assert_eq!(price.currencies[0].tax_behavior.as_str(), "inferred");
}
