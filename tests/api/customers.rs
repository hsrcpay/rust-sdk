use hsrcpay::customers::{
    AddPendingInvoiceItemParams, AddressType, CreateCustomerAddressParams, CreateCustomerParams,
    CreateCustomerParamsAddress, InvoicePendingInvoiceItemParams, ListCustomersParams, ListCustomersParamsOrderBy,
    ListPendingInvoiceItemsParams, ListPendingInvoiceItemsParamsStatus, PendingInvoiceItemInvoiceResultLineType,
    PendingInvoiceItemInvoiceResultStatus, RetrieveCustomerParams, UpdateCustomerAddressParams, UpdateCustomerParams,
};
use hsrcpay::payment_providers::BooleanText;
use hsrcpay::payments::ListPaymentsParamsCustomerOp;
use hsrcpay::{Currency, ErrorKind};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
    requests,
};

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

pub fn customer() -> Value {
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

fn pending_item() -> Value {
    json!({
        "id": "pii_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "subscription_id": null,
        "key": "setup-fee-1",
        "group_key": "setup",
        "description": "Setup fee",
        "amount": "1500",
        "currency": "USD",
        "occurred_at": "2026-06-13T09:09:18.120Z",
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
        "status": "pending",
    })
}

#[tokio::test]
async fn create_sends_the_body_and_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/customers")).respond_with(created(customer())).mount(&server).await;

    let params = CreateCustomerParams::new("Ada Lovelace")
        .account_id("acc_test_1")
        .email(Some("ada@example.com".into()))
        .phone(None)
        .external_reference(Some("crm-1042".into()))
        .addresses(vec![
            CreateCustomerParamsAddress::new(AddressType::Billing, "TR").city(Some("Istanbul".into())).is_default(true),
        ]);
    let customer = client(&server).customers().create(params).await.unwrap();
    assert_eq!(customer.id, "cus_test_1");
    assert_eq!(customer.phone, None);
    assert_eq!(customer.addresses[0].r#type, AddressType::Billing);
    assert_eq!(customer.metadata["segment"], "vip");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "name": "Ada Lovelace",
            "email": "ada@example.com",
            "phone": null,
            "external_reference": "crm-1042",
            "addresses": [{ "type": "BILLING", "country": "TR", "city": "Istanbul", "is_default": true }],
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_customer() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/customers/cus_test_1")).respond_with(ok(customer())).mount(&server).await;

    let customer = client(&server).customers().retrieve("cus_test_1", RetrieveCustomerParams::new()).await.unwrap();
    assert_eq!(customer.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(customer.addresses[0].label, None);
    assert_eq!(customer.addresses[0].zip.as_deref(), Some("34710"));
    assert_eq!(customer.stats, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_can_include_the_stats() {
    let server = MockServer::start().await;
    let mut body = customer();
    body["stats"] = json!({
        "payment_count": 3,
        "paid_by_currency": [{ "currency": "USD", "amount_minor": "7500" }],
        "subscription": { "id": "sub_1", "status": "active", "plan_name": "Pro" },
    });
    Mock::given(method("GET")).and(path("/v1/customers/cus_test_1")).respond_with(ok(body)).mount(&server).await;

    let customer = client(&server)
        .customers()
        .retrieve("cus_test_1", RetrieveCustomerParams::new().include_stats(true))
        .await
        .unwrap();
    let stats = customer.stats.unwrap();
    assert_eq!(stats.payment_count, 3);
    assert_eq!(stats.paid_by_currency[0].amount_minor, "7500");
    assert_eq!(stats.subscription.unwrap().plan_name.as_deref(), Some("Pro"));
    assert_eq!(query(&only_request(&server).await), pairs(&[("include_stats", "true")]));
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/customers")).respond_with(page(vec![customer()])).mount(&server).await;

    let params = ListCustomersParams::new()
        .external_reference("crm-1042")
        .email("ada@")
        .email_op(ListPaymentsParamsCustomerOp::StartsWith)
        .guest(BooleanText::False)
        .has_active_subscription(BooleanText::True)
        .order_by(ListCustomersParamsOrderBy::Name);
    let customers = client(&server).customers().list(params).await.unwrap();
    assert_eq!(customers.data[0].external_reference.as_deref(), Some("crm-1042"));

    let request = only_request(&server).await;
    let expected = pairs(&[
        ("email", "ada@"),
        ("email_op", "starts_with"),
        ("external_reference", "crm-1042"),
        ("guest", "false"),
        ("has_active_subscription", "true"),
        ("order_by", "name"),
    ]);
    assert_eq!(query(&request), expected);
}

#[tokio::test]
async fn update_sends_a_patch_with_the_changed_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/customers/cus_test_1"))
        .respond_with(ok(customer()))
        .mount(&server)
        .await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("segment".into(), json!("vip"));
    let params = UpdateCustomerParams::new().name(Some("Ada King".into())).phone(None).metadata(metadata);
    let customer = client(&server).customers().update("cus_test_1", params).await.unwrap();
    assert_eq!(customer.id, "cus_test_1");

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(body(&request), json!({ "name": "Ada King", "phone": null, "metadata": { "segment": "vip" } }));
}

#[tokio::test]
async fn a_malformed_email_is_refused_before_sending() {
    let server = MockServer::start().await;
    let params = UpdateCustomerParams::new().email("ada.example.com");
    let error = client(&server).customers().update("cus_test_1", params).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    let text = error.to_string();
    assert!(text.contains("email must match"), "{text}");
    assert!(!text.contains("ada.example.com"), "{text}");
    assert!(requests(&server).await.is_empty(), "nothing was sent");
}

#[tokio::test]
async fn delete_sends_a_delete() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/customers/cus_test_1"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    client(&server).customers().delete("cus_test_1").await.unwrap();
    assert!(only_request(&server).await.body.is_empty());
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

    let params =
        CreateCustomerAddressParams::new(AddressType::Shipping, false, "TR").city("Ankara").line1("Ataturk Blv. 1");
    let address = client(&server).customers().addresses().create("cus_test_1", params).await.unwrap();
    assert_eq!(address.id, "addr_test_1");
    assert!(address.is_default);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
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
        .update("cus_test_1", "addr_test_1", UpdateCustomerAddressParams::new().city("Dallas"))
        .await
        .unwrap();
    assert_eq!(address.country, "TR");

    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "city": "Dallas" }));
}

#[tokio::test]
async fn addresses_mark_primary_posts_an_empty_object() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/addresses/addr_test_1/mark-primary"))
        .respond_with(ok(address()))
        .mount(&server)
        .await;

    let address = client(&server).customers().addresses().mark_primary("cus_test_1", "addr_test_1").await.unwrap();
    assert!(address.is_default);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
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
    only_request(&server).await;
}

#[tokio::test]
async fn pending_invoice_items_list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/pending-invoice-items"))
        .respond_with(page(vec![pending_item()]))
        .mount(&server)
        .await;

    let params = ListPendingInvoiceItemsParams::new()
        .status(ListPendingInvoiceItemsParamsStatus::Pending)
        .subscription_id("sub_test_1");
    let items = client(&server).customers().pending_invoice_items().list("cus_test_1", params).await.unwrap();
    assert_eq!(items.data[0].amount, "1500");
    assert_eq!(items.data[0].status, ListPendingInvoiceItemsParamsStatus::Pending);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("status", "pending"), ("subscription_id", "sub_test_1")]));
}

#[tokio::test]
async fn pending_invoice_items_add_sends_the_item() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/pending-invoice-items"))
        .respond_with(created(pending_item()))
        .mount(&server)
        .await;

    let params = AddPendingInvoiceItemParams::new("setup-fee-1", "setup", "Setup fee", 1500, Currency::Usd)
        .subscription_id(None)
        .source_type(Some("order".into()));
    let item = client(&server).customers().pending_invoice_items().add("cus_test_1", params).await.unwrap();
    assert_eq!(item.key, "setup-fee-1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({
            "key": "setup-fee-1", "group_key": "setup", "description": "Setup fee", "amount": 1500,
            "currency": "USD", "subscription_id": null, "source_type": "order",
        })
    );
}

#[tokio::test]
async fn pending_invoice_items_invoice_sends_the_currency() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/pending-invoice-items/invoice"))
        .respond_with(ok(json!({
            "id": "inv_test_1", "account_id": "acc_test_1", "customer_id": "cus_test_1", "status": "open",
            "reason": "manual", "currency": "USD", "subtotal": 1500, "tax_amount": 0, "discount_amount": 0,
            "credit_amount": 0, "total": 1500, "amount_due": 1500, "amount_paid": 0, "amount_remaining": 1500,
            "metadata": {}, "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
            "lines": [{
                "id": "il_1", "invoice_id": "inv_test_1", "type": "pending_invoice_items", "description": "Setup fee",
                "amount": 1500, "currency": "USD", "metadata": {},
                "created_at": "2026-06-13T09:09:18.120Z", "updated_at": "2026-06-13T09:09:18.120Z",
            }],
        })))
        .mount(&server)
        .await;

    let invoice = client(&server)
        .customers()
        .pending_invoice_items()
        .invoice("cus_test_1", InvoicePendingInvoiceItemParams::new(Currency::Usd))
        .await
        .unwrap();
    assert_eq!(invoice.status, PendingInvoiceItemInvoiceResultStatus::Open);
    assert_eq!(invoice.total, 1500);
    assert_eq!(invoice.lines[0].r#type, PendingInvoiceItemInvoiceResultLineType::PendingInvoiceItems);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "currency": "USD" }));
}

#[tokio::test]
async fn pending_invoice_items_void_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut voided = pending_item();
    voided["status"] = json!("voided");
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/pending-invoice-items/pii_test_1/void"))
        .respond_with(ok(voided))
        .mount(&server)
        .await;

    let item = client(&server).customers().pending_invoice_items().void("cus_test_1", "pii_test_1").await.unwrap();
    assert_eq!(item.status, ListPendingInvoiceItemsParamsStatus::Voided);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = customer();
    newer["addresses"][0]["type"] = json!("PICKUP");
    newer["addresses"][0]["geo"] = json!({ "lat": 41.0 });
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let customer = client(&server).customers().retrieve("cus_test_1", RetrieveCustomerParams::new()).await.unwrap();
    assert_eq!(customer.addresses[0].r#type, AddressType::Unknown("PICKUP".into()));
}
