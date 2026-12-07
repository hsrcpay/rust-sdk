use hsrcpay::ErrorKind;
use hsrcpay::customers::{
    AddressType, CreateCustomer, CreateCustomerAddress, CustomerAddressInput, ListCustomers, UpdateCustomer,
    UpdateCustomerAddress,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, created, ok, only_request, page, query};

fn address() -> Value {
    json!({
        "id": "addr_test_1",
        "customer_id": "cus_test_1",
        "type": "BILLING",
        "is_default": true,
        "label": null,
        "country": "TR",
        "city": "Istanbul",
        "state": null,
        "line1": "Bagdat Cd. 1",
        "line2": null,
        "zip": "34710",
        "deleted": false,
        "deleted_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
    })
}

fn customer() -> Value {
    json!({
        "id": "cus_test_1",
        "account_id": "acc_test_1",
        "name": "Ada Lovelace",
        "email": "ada@example.com",
        "phone": null,
        "country": "TR",
        "external_reference": "crm-1042",
        "alternate_emails": [],
        "is_guest": false,
        "metadata": { "segment": "vip" },
        "deleted": false,
        "addresses": [address()],
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

#[tokio::test]
async fn create_sends_the_body_and_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/customers")).respond_with(created(customer())).mount(&server).await;

    let params = CreateCustomer::new("Ada Lovelace")
        .account_id("acc_test_1")
        .email("ada@example.com")
        .external_reference("crm-1042")
        .addresses(vec![CustomerAddressInput::new(AddressType::Billing, "TR").city("Istanbul").is_default(true)]);
    let customer = client(&server).customers().create(params).await.unwrap();
    assert_eq!(customer.id, "cus_test_1");
    assert_eq!(customer.phone, None);
    assert_eq!(customer.addresses[0].r#type, AddressType::Billing);
    assert_eq!(customer.metadata["segment"], "vip");

    let request = only_request(&server).await;
    assert_eq!(query(&request), [("account_id".to_owned(), "acc_test_1".to_owned())]);
    assert_eq!(
        body(&request),
        json!({
            "name": "Ada Lovelace",
            "email": "ada@example.com",
            "external_reference": "crm-1042",
            "addresses": [{ "type": "BILLING", "country": "TR", "city": "Istanbul", "is_default": true }],
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_customer() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/customers/cus_test_1")).respond_with(ok(customer())).mount(&server).await;

    let customer = client(&server).customers().retrieve("cus_test_1").await.unwrap();
    assert_eq!(customer.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(customer.addresses[0].label, None);
    assert_eq!(customer.addresses[0].zip.as_deref(), Some("34710"));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/customers")).respond_with(page(vec![customer()])).mount(&server).await;

    let params = ListCustomers::new().external_reference("crm-1042").limit(10u32);
    let customers = client(&server).customers().list(params).await.unwrap();
    assert_eq!(customers.data[0].external_reference.as_deref(), Some("crm-1042"));

    let request = only_request(&server).await;
    let expected = [("external_reference", "crm-1042"), ("limit", "10")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn update_sends_the_changed_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/customers/cus_test_1"))
        .respond_with(ok(customer()))
        .mount(&server)
        .await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("segment".into(), json!("vip"));
    let params = UpdateCustomer::new().name("Ada King").metadata(metadata);
    let customer = client(&server).customers().update("cus_test_1", params).await.unwrap();
    assert_eq!(customer.id, "cus_test_1");

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "name": "Ada King", "metadata": { "segment": "vip" } }));
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "message": "success", "success": true })))
        .mount(&server)
        .await;

    client(&server).customers().delete("cus_test_1").await.unwrap();
}

#[tokio::test]
async fn delete_exposes_the_active_subscriptions_refusal() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "code": "customer_has_active_subscriptions" })))
        .mount(&server)
        .await;

    let error = client(&server).customers().delete("cus_test_1").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(error.error_code(), Some("customer_has_active_subscriptions"));
}

#[tokio::test]
async fn addresses_create_sends_the_address() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/addresses"))
        .respond_with(ok(address()))
        .mount(&server)
        .await;

    let params = CreateCustomerAddress::new(AddressType::Shipping, false, "TR").city("Ankara").line1("Ataturk Blv. 1");
    let address = client(&server).customers().addresses().create("cus_test_1", params).await.unwrap();
    assert_eq!(address.id, "addr_test_1");
    assert!(address.is_default);

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({ "type": "SHIPPING", "is_default": false, "country": "TR", "city": "Ankara", "line1": "Ataturk Blv. 1" })
    );
}

#[tokio::test]
async fn addresses_update_sends_the_changed_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/customers/cus_test_1/addresses/addr_test_1"))
        .respond_with(ok(address()))
        .mount(&server)
        .await;

    let address = client(&server)
        .customers()
        .addresses()
        .update("cus_test_1", "addr_test_1", UpdateCustomerAddress::new().city("Dallas"))
        .await
        .unwrap();
    assert_eq!(address.country, "TR");

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "city": "Dallas" }));
}

#[tokio::test]
async fn addresses_mark_primary_posts_an_empty_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/addresses/addr_test_1/mark-primary"))
        .respond_with(ok(address()))
        .mount(&server)
        .await;

    let address = client(&server).customers().addresses().mark_primary("cus_test_1", "addr_test_1").await.unwrap();
    assert!(address.is_default);

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({}));
}

#[tokio::test]
async fn addresses_delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1/addresses/addr_test_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "message": "success", "success": true })))
        .mount(&server)
        .await;

    client(&server).customers().addresses().delete("cus_test_1", "addr_test_1").await.unwrap();
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = customer();
    newer["addresses"][0]["type"] = json!("PICKUP");
    newer["addresses"][0]["geo"] = json!({ "lat": 41.0 });
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let customer = client(&server).customers().retrieve("cus_test_1").await.unwrap();
    assert_eq!(customer.addresses[0].r#type, AddressType::Unknown("PICKUP".into()));
}
