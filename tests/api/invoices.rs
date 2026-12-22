use hsrcpay::Currency;
use hsrcpay::customers::{
    PendingInvoiceItemInvoiceResultCollectionBehavior as CollectionBehavior,
    PendingInvoiceItemInvoiceResultLineType as LineType, PendingInvoiceItemInvoiceResultReason as InvoiceReason,
    PendingInvoiceItemInvoiceResultStatus as InvoiceStatus,
};
use hsrcpay::invoices::{
    AddInvoiceLineItemParams, CreateInvoiceParams, CreateInvoiceParamsLine, ListInvoicesParams, PayInvoiceParams,
    SummaryInvoiceParams, UpdateInvoiceLineItemParams, UpdateInvoiceLineItemParamsLine, UpdateInvoiceParams,
    UpdateInvoiceParamsInvoice,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
    requests,
};

fn line() -> Value {
    json!({
        "id": "inli_test_1",
        "invoice_id": "in_test_1",
        "type": "custom",
        "description": "Setup fee",
        "quantity": 1,
        "quantity_decimal": null,
        "unit_amount": 1000,
        "amount": 1000,
        "currency": "TRY",
        "subscription_id": null,
        "subscription_item_id": null,
        "price_id": null,
        "period_start": null,
        "period_end": null,
        "meter_id": null,
        "usage_quantity": null,
        "usage_period_start": null,
        "usage_period_end": null,
        "metadata": {},
        "created_at": "2026-12-05T10:00:00.000Z",
        "updated_at": "2026-12-05T10:00:00.000Z",
    })
}

fn usage_line() -> Value {
    json!({
        "id": "inli_test_2",
        "invoice_id": "in_test_1",
        "type": "usage",
        "description": "API calls",
        "quantity": null,
        "quantity_decimal": "1.5",
        "unit_amount": 200,
        "amount": 300,
        "currency": "TRY",
        "subscription_id": "sub_test_1",
        "subscription_item_id": "subi_test_1",
        "price_id": "price_test_1",
        "period_start": "2026-11-01T00:00:00.000Z",
        "period_end": "2026-12-01T00:00:00.000Z",
        "meter_id": "mtr_test_1",
        "usage_quantity": 1500000000,
        "usage_period_start": "2026-11-01T00:00:00.000Z",
        "usage_period_end": "2026-12-01T00:00:00.000Z",
        "metadata": {},
        "created_at": "2026-12-01T00:00:00.000Z",
        "updated_at": "2026-12-01T00:00:00.000Z",
    })
}

fn invoice(status: &str) -> Value {
    json!({
        "id": "in_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "subscription_id": null,
        "status": status,
        "reason": "manual",
        "currency": "TRY",
        "subtotal": 1300,
        "tax_amount": 0,
        "discount_amount": 0,
        "credit_amount": 0,
        "total": 1300,
        "amount_due": 1300,
        "amount_paid": 0,
        "amount_remaining": 1300,
        "due_at": null,
        "finalized_at": null,
        "paid_at": null,
        "voided_at": null,
        "expired_at": null,
        "public_token": null,
        "hosted_url": null,
        "pdf_url": null,
        "number": null,
        "description": "Onboarding",
        "collection_behavior": null,
        "overdue_at": null,
        "idempotency_key": null,
        "customer_snapshot": null,
        "metadata": { "order": "o1" },
        "created_at": "2026-12-05T10:00:00.000Z",
        "updated_at": "2026-12-05T10:00:00.000Z",
        "lines": [line(), usage_line()],
    })
}

fn open_invoice() -> Value {
    let mut open = invoice("open");
    open["number"] = json!("INV-000042");
    open["finalized_at"] = json!("2026-12-05T11:00:00.000Z");
    open["due_at"] = json!("2026-12-12T11:00:00.000Z");
    open["hosted_url"] = json!("https://pay.example/invoice/tok_1");
    open["customer_snapshot"] = json!({ "id": "cus_test_1", "name": "Ada", "addresses": [] });
    open
}

#[tokio::test]
async fn create_sends_the_body_and_account_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/invoices")).respond_with(created(invoice("draft"))).mount(&server).await;

    let params = CreateInvoiceParams::new("cus_test_1", Currency::Try)
        .account_id("acc_test_1")
        .description(Some("Onboarding".into()))
        .lines(vec![
            CreateInvoiceParamsLine::new(LineType::Custom, "Setup fee", 1000, Currency::Try)
                .unit_amount(Some(json!(1000))),
        ]);
    let invoice = client(&server).invoices().create(params).await.unwrap();
    assert_eq!(invoice.status, InvoiceStatus::Draft);
    assert_eq!(invoice.reason, InvoiceReason::Manual);
    assert_eq!(invoice.total, 1300);
    assert_eq!(invoice.lines.len(), 2);
    assert_eq!(invoice.lines[0].r#type, LineType::Custom);
    let usage = &invoice.lines[1];
    assert_eq!(usage.quantity, None);
    assert_eq!(usage.quantity_decimal.as_deref(), Some("1.5"));
    assert_eq!(usage.usage_quantity, Some(1_500_000_000.0));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "customer_id": "cus_test_1",
            "currency": "TRY",
            "description": "Onboarding",
            "lines": [{
                "type": "custom",
                "description": "Setup fee",
                "amount": 1000,
                "currency": "TRY",
                "unit_amount": 1000,
            }],
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_invoice() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/invoices/in_test_1"))
        .respond_with(ok(open_invoice()))
        .mount(&server)
        .await;

    let invoice = client(&server).invoices().retrieve("in_test_1").await.unwrap();
    assert_eq!(invoice.status, InvoiceStatus::Open);
    assert_eq!(invoice.number.as_deref(), Some("INV-000042"));
    assert_eq!(invoice.customer_snapshot.unwrap()["name"], "Ada");
    assert_eq!(invoice.metadata["order"], "o1");
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/invoices")).respond_with(page(vec![open_invoice()])).mount(&server).await;

    let params =
        ListInvoicesParams::new().customer_id("cus_test_1").subscription_id("sub_test_1").status(InvoiceStatus::Open);
    let invoices = client(&server).invoices().list(params).await.unwrap();
    assert_eq!(invoices.data[0].amount_due, 1300);

    let request = only_request(&server).await;
    let expected = pairs(&[("customer_id", "cus_test_1"), ("status", "open"), ("subscription_id", "sub_test_1")]);
    assert_eq!(query(&request), expected);
}

#[tokio::test]
async fn update_wraps_the_fields_in_invoice() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/invoices/in_test_1"))
        .respond_with(ok(invoice("draft")))
        .mount(&server)
        .await;

    let fields =
        UpdateInvoiceParamsInvoice::new().description(None).collection_behavior(Some(CollectionBehavior::Email));
    client(&server).invoices().update("in_test_1", UpdateInvoiceParams::new(fields)).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(body(&request), json!({ "invoice": { "description": null, "collection_behavior": "email" } }));
}

#[tokio::test]
async fn delete_accepts_an_empty_204() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/invoices/in_test_1"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    client(&server).invoices().delete("in_test_1").await.unwrap();
    only_request(&server).await;
}

#[tokio::test]
async fn state_changes_post_to_their_routes_without_a_body() {
    let server = MockServer::start().await;
    let mut paid = open_invoice();
    paid["status"] = json!("paid");
    paid["paid_at"] = json!("2026-12-06T00:00:00.000Z");
    paid["amount_paid"] = json!(1300);
    paid["amount_remaining"] = json!(0);
    let mut written_off = open_invoice();
    written_off["status"] = json!("uncollectible");
    let mut voided = open_invoice();
    voided["status"] = json!("void");
    voided["voided_at"] = json!("2026-12-06T00:00:00.000Z");
    for (route, reply) in [
        ("/v1/invoices/in_test_1/finalize", open_invoice()),
        ("/v1/invoices/in_test_1/mark-paid", paid),
        ("/v1/invoices/in_test_1/mark-uncollectible", written_off),
        ("/v1/invoices/in_test_1/void", voided),
    ] {
        Mock::given(method("POST")).and(path(route)).respond_with(ok(reply)).mount(&server).await;
    }

    let client = client(&server);
    let invoices = client.invoices();
    assert_eq!(invoices.finalize("in_test_1").await.unwrap().status, InvoiceStatus::Open);
    let paid = invoices.mark_paid("in_test_1").await.unwrap();
    assert_eq!(paid.status, InvoiceStatus::Paid);
    assert_eq!(paid.amount_remaining, 0);
    assert_eq!(invoices.mark_uncollectible("in_test_1").await.unwrap().status, InvoiceStatus::Uncollectible);
    let voided = invoices.void("in_test_1").await.unwrap();
    assert_eq!(voided.status, InvoiceStatus::Void);
    assert_eq!(voided.voided_at.as_deref(), Some("2026-12-06T00:00:00.000Z"));

    for request in requests(&server).await {
        assert!(request.body.is_empty());
        assert_generated_idempotency_key(&request);
    }
}

#[tokio::test]
async fn pay_charges_the_invoice_and_reads_the_outcome() {
    let server = MockServer::start().await;
    let mut paid = open_invoice();
    paid["status"] = json!("paid");
    Mock::given(method("POST"))
        .and(path("/v1/invoices/in_test_1/pay"))
        .respond_with(ok(json!({ "invoice": paid, "charged": true, "payment_id": "pmt_test_1", "failure_code": null })))
        .mount(&server)
        .await;

    let result =
        client(&server).invoices().pay("in_test_1", PayInvoiceParams::new().account_id("acc_test_1")).await.unwrap();
    assert!(result.charged);
    assert_eq!(result.payment_id.as_deref(), Some("pmt_test_1"));
    assert_eq!(result.invoice.status, InvoiceStatus::Paid);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({}));
}

#[tokio::test]
async fn summary_reads_open_and_overdue_amounts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/invoices/summary"))
        .respond_with(ok(json!({ "currencies": [
            { "currency": "TRY", "open_amount": 1300, "open_count": 1, "overdue_amount": 0, "overdue_count": 0 },
        ] })))
        .mount(&server)
        .await;

    let summary =
        client(&server).invoices().summary(SummaryInvoiceParams::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(summary.currencies[0].open_amount, 1300);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn lines_add_sends_the_line() {
    let server = MockServer::start().await;
    let mut discount = line();
    discount["type"] = json!("discount");
    discount["amount"] = json!(-200);
    discount["unit_amount"] = json!(null);
    Mock::given(method("POST"))
        .and(path("/v1/invoices/in_test_1/lines"))
        .respond_with(created(discount))
        .mount(&server)
        .await;

    let params = AddInvoiceLineItemParams::new(LineType::Discount, "Promo", -200, Currency::Try)
        .quantity(1)
        .metadata(serde_json::Map::from_iter([("code".to_owned(), json!("WELCOME"))]));
    let line = client(&server).invoices().lines().add("in_test_1", params).await.unwrap();
    assert_eq!(line.r#type, LineType::Discount);
    assert_eq!(line.amount, -200);
    assert_eq!(line.unit_amount, None);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    let sent = body(&request);
    assert_eq!(sent["type"], "discount");
    assert_eq!(sent["description"], "Promo");
    assert_eq!(sent["amount"], -200);
    assert_eq!(sent["currency"], "TRY");
    assert_eq!(sent["quantity"].as_f64(), Some(1.0));
    assert_eq!(sent["metadata"], json!({ "code": "WELCOME" }));
}

#[tokio::test]
async fn lines_update_wraps_the_fields_in_line() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/invoices/in_test_1/lines/inli_test_1"))
        .respond_with(ok(line()))
        .mount(&server)
        .await;

    let fields =
        UpdateInvoiceLineItemParamsLine::new().description("Setup fee (discounted)").amount(800).unit_amount(None);
    let line = client(&server)
        .invoices()
        .lines()
        .update("in_test_1", "inli_test_1", UpdateInvoiceLineItemParams::new(fields))
        .await
        .unwrap();
    assert_eq!(line.id, "inli_test_1");

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(
        body(&request),
        json!({ "line": {
            "description": "Setup fee (discounted)",
            "unit_amount": null,
            "amount": 800,
        } })
    );
}

#[tokio::test]
async fn lines_remove_accepts_an_empty_204() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/invoices/in_test_1/lines/inli_test_1"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    client(&server).invoices().lines().remove("in_test_1", "inli_test_1").await.unwrap();
    only_request(&server).await;
}

#[tokio::test]
async fn a_line_refusal_carries_its_code() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "code": "system_line_not_removable" })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({ "code": "system_line_type_not_allowed" })))
        .mount(&server)
        .await;

    let error = client(&server).invoices().lines().remove("in_test_1", "inli_test_2").await.unwrap_err();
    assert_eq!(error.status(), Some(409));
    assert_eq!(error.error_code(), Some("system_line_not_removable"));

    let params = AddInvoiceLineItemParams::new(LineType::Usage, "Usage", 100, Currency::Try);
    let error = client(&server).invoices().lines().add("in_test_1", params).await.unwrap_err();
    assert_eq!(error.status(), Some(400));
    assert_eq!(error.error_code(), Some("system_line_type_not_allowed"));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = open_invoice();
    newer["status"] = json!("disputed");
    newer["reason"] = json!("one_off");
    newer["collection_behavior"] = json!("bank_transfer");
    newer["a_new_field"] = json!({ "nested": true });
    newer["lines"][0]["type"] = json!("shipping");
    newer["lines"][0]["new"] = json!(1);
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let invoice = client(&server).invoices().retrieve("in_test_1").await.unwrap();
    assert_eq!(invoice.status, InvoiceStatus::Unknown("disputed".into()));
    assert_eq!(invoice.reason.as_str(), "one_off");
    assert_eq!(invoice.collection_behavior, Some(CollectionBehavior::Unknown("bank_transfer".into())));
    assert_eq!(invoice.lines[0].r#type.as_str(), "shipping");
}
