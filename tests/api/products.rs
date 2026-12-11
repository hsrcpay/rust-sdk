use hsrcpay::Currency;
use hsrcpay::prices::{PriceData, PriceInterval, PriceType};
use hsrcpay::products::{
    CreateProduct, ListProducts, MarketingFeature, PackageDimensions, ProductStatus, ProductType, UpdateProduct,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, created, ok, only_request, page, query};
use crate::prices::price;

fn product() -> Value {
    json!({
        "object": "product",
        "id": "prod_test_1",
        "account_id": "ac_test_1",
        "lookup_key": "pro",
        "name": "Pro plan",
        "description": null,
        "status": "active",
        "active": true,
        "type": "good",
        "category": null,
        "images": ["https://example.com/pro.png"],
        "marketing_features": [{ "name": "Unlimited seats" }],
        "package_dimensions": { "height": 1.5, "length": 20, "weight": 0.4, "width": 10 },
        "shippable": true,
        "statement_descriptor": null,
        "tax_code": null,
        "unit_label": "seat",
        "entitlement_priority": 0,
        "url": null,
        "default_price_id": "price_test_1",
        "default_price": price(),
        "metadata": {},
        "prices": [price()],
        "archived_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

#[tokio::test]
async fn create_sends_the_product_and_its_default_price() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/products")).respond_with(created(product())).mount(&server).await;

    let params = CreateProduct::new("Pro plan")
        .r#type(ProductType::Good)
        .marketing_features([MarketingFeature::new("Unlimited seats")])
        .package_dimensions(PackageDimensions::new(1.5, 20.0, 0.4, 10.0))
        .unit_label("seat")
        .default_price_data(
            PriceData::new(PriceType::Recurring, Currency::Try).interval(PriceInterval::Month).amount(29900i64),
        );
    let product = client(&server).products().create(params).await.unwrap();
    assert_eq!(product.id, "prod_test_1");
    assert_eq!(product.default_price.unwrap().amount, 29900);
    assert_eq!(product.package_dimensions.unwrap().weight, 0.4);

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({
            "name": "Pro plan",
            "type": "good",
            "marketing_features": [{ "name": "Unlimited seats" }],
            "package_dimensions": { "height": 1.5, "length": 20.0, "weight": 0.4, "width": 10.0 },
            "unit_label": "seat",
            "default_price_data": { "type": "recurring", "currency": "TRY", "interval": "month", "amount": 29900 },
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_product() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/products/prod_test_1")).respond_with(ok(product())).mount(&server).await;

    let product = client(&server).products().retrieve("prod_test_1").await.unwrap();
    assert_eq!(product.status, ProductStatus::Active);
    assert_eq!(product.r#type, ProductType::Good);
    assert_eq!(product.marketing_features[0].name, "Unlimited seats");
    assert_eq!(product.prices.len(), 1);
    assert_eq!(product.description, None);
    assert_eq!(product.shippable, Some(true));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/products")).respond_with(page(vec![product()])).mount(&server).await;

    let params = ListProducts::new().status(ProductStatus::Active).query("pro").limit(10u32);
    let products = client(&server).products().list(params).await.unwrap();
    assert_eq!(products.data[0].lookup_key, "pro");

    let request = only_request(&server).await;
    let expected = [("limit", "10"), ("query", "pro"), ("status", "active")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn update_sends_values_and_nulls() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).and(path("/v1/products/prod_test_1")).respond_with(ok(product())).mount(&server).await;

    let params = UpdateProduct::new().name("Pro").default_price_id(None).category(Some("software".to_owned()));
    client(&server).products().update("prod_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "name": "Pro", "default_price_id": null, "category": "software" }));
}

#[tokio::test]
async fn update_status_sends_the_status() {
    let server = MockServer::start().await;
    let mut inactive = product();
    inactive["status"] = json!("inactive");
    inactive["active"] = json!(false);
    Mock::given(method("POST"))
        .and(path("/v1/products/prod_test_1/status"))
        .respond_with(ok(inactive))
        .mount(&server)
        .await;

    let product = client(&server).products().update_status("prod_test_1", ProductStatus::Inactive).await.unwrap();
    assert!(!product.active);

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "status": "inactive" }));
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/products/prod_test_1"))
        .respond_with(ok(json!({ "success": true })))
        .mount(&server)
        .await;

    let result = client(&server).products().delete("prod_test_1").await.unwrap();
    assert!(result.success);
    let request = only_request(&server).await;
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn usage_reads_the_counts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/products/prod_test_1/usage"))
        .respond_with(ok(json!({
            "object": "product_usage",
            "product_id": "prod_test_1",
            "prices": 2,
            "payments": 5,
            "charges": 6,
            "checkout_session_line_items": 3,
            "payment_link_line_items": 0,
            "invoice_line_items": 1,
            "deletable": false,
        })))
        .mount(&server)
        .await;

    let usage = client(&server).products().usage("prod_test_1").await.unwrap();
    assert_eq!(usage.payments, 5);
    assert_eq!(usage.invoice_line_items, 1);
    assert!(!usage.deletable);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = product();
    newer["type"] = json!("digital");
    newer["status"] = json!("draft");
    newer["a_new_field"] = json!([1, 2]);
    newer["marketing_features"] = json!([{ "name": "Fast", "icon": "bolt" }]);
    newer["default_price"]["currency"] = json!("JPY");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let product = client(&server).products().retrieve("prod_test_1").await.unwrap();
    assert_eq!(product.r#type, ProductType::Unknown("digital".into()));
    assert_eq!(product.status.as_str(), "draft");
    assert_eq!(product.default_price.unwrap().currency.as_str(), "JPY");
}
