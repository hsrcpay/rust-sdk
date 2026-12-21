use hsrcpay::Currency;
use hsrcpay::checkout_sessions::{
    CheckoutSessionAmountMode, CheckoutSessionCollectAddress, CheckoutSessionCustomFieldsSchemaType,
    CheckoutSessionInvoiceStatus, CheckoutSessionLineItemCatalogPriceInterval, CheckoutSessionLineItemSourceType,
    CheckoutSessionStatus, CreateCheckoutSessionParams, CreateCheckoutSessionParamsLineItem,
    ListCheckoutSessionsParams, PrepareCheckoutParams, PrepareCheckoutParamsPayer, SearchCheckoutSessionsParams,
    UpdateCheckoutAmountParams, UpdateCheckoutSessionParams,
};
use hsrcpay::payments::{PaymentNextAction, PaymentStatus};
use hsrcpay::products::ProductDefaultPriceType;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, header, idempotency_key, ok, only_request, page, pairs,
    public_client, query, requests,
};

fn line_item() -> Value {
    json!({
        "object": "checkout_session_line_item",
        "id": "csli_test_1",
        "checkout_session_id": "cs_test_1",
        "source_type": "PRODUCT_PRICE",
        "product_id": "prod_test_1",
        "price_id": "price_test_1",
        "name": "Pro plan",
        "description": null,
        "unit_amount": 29900,
        "currency": "TRY",
        "quantity": 2,
        "subtotal": 59800,
        "display_order": 0,
        "created_at": "2026-06-13T09:09:18.120Z",
        "catalog": null,
    })
}

fn payer_fields() -> Value {
    json!({
        "custom_fields_values": null,
        "payer_name": null,
        "payer_email": null,
        "payer_phone": null,
        "payer_ip_address": null,
        "payer_user_agent": null,
        "payer_locale": null,
        "billing_address": null,
        "shipping_address": null,
    })
}

/// A session as the secret-key routes return it.
pub fn checkout_session() -> Value {
    let mut session = json!({
        "object": "checkout_session",
        "id": "cs_test_1",
        "account_id": "ac_test_1",
        "payment_link_id": null,
        "business_logo_url": null,
        "business_name": "Acme",
        "status": "PENDING",
        "currency": "TRY",
        "token": "cst_test_abc",
        "amount_mode": "LINE_ITEMS",
        "fixed_amount": null,
        "customer_input_min": null,
        "customer_input_max": null,
        "customer_input_preset": null,
        "customer_entered_amount": null,
        "final_amount": 59800,
        "collect_address": "NONE",
        "collect_name": false,
        "collect_phone": false,
        "after_completion_type": "HOSTED_PAGE",
        "after_completion_url": null,
        "after_completion_message": null,
        "customer_id": null,
        "payment_id": null,
        "expires_at": "2026-06-13T09:19:18.120Z",
        "completed_at": null,
        "cancelled_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
        "metadata": { "order_id": "ORD-42" },
        "wallet_ids": [],
        "top_up_wallet_id": null,
        "sandbox_mode": true,
    });
    for (key, value) in payer_fields().as_object().unwrap() {
        session[key] = value.clone();
    }
    session["custom_fields_schema"] = json!([
        { "key": "company", "label": "Company", "type": "TEXT", "required": false, "placeholder": null, "display_order": 0 }
    ]);
    session["line_items"] = json!([line_item()]);
    session
}

/// A session as the hosted checkout (token) routes return it.
fn hosted_session() -> Value {
    let mut session = checkout_session();
    session["line_items"][0]["catalog"] = json!({
        "product": {
            "id": "prod_test_1", "name": "Pro plan", "description": null,
            "images": [], "marketing_features": ["Unlimited seats"], "unit_label": "seat", "url": null,
        },
        "price": {
            "id": "price_test_1", "type": "recurring", "interval": "MONTH", "interval_count": 1,
            "usage_type": "licensed", "trial_period_days": null,
        },
    });
    session["payment_method_types"] = json!(["card", "wallet"]);
    session["payment_methods"] = json!([{
        "method_key": "card:visa",
        "kind": "card",
        "label": "Visa",
        "customer_actions": ["three_ds"],
        "customer_countries": null,
    }]);
    session["payment"] = json!({ "id": "pmt_test_1", "status": "REQUIRES_ACTION", "next_action": { "type": "redirect", "url": "https://pay.example/r/1" }, "wallet_id": null, "wallet_amount": 0 });
    session
}

#[tokio::test]
async fn create_sends_the_body_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/checkout-sessions"))
        .respond_with(created(checkout_session()))
        .mount(&server)
        .await;

    let params = CreateCheckoutSessionParams::new(Currency::Try)
        .account_id("ac_test_1")
        .line_items([CreateCheckoutSessionParamsLineItem::new("price_test_1").quantity(2)])
        .success_url("https://example.com/thanks")
        .expires_at("2026-06-13T09:39:18.120Z");
    let session = client(&server).checkout_sessions().create(params).await.unwrap();
    assert_eq!(session.token, "cst_test_abc");
    assert_eq!(session.amount_mode, CheckoutSessionAmountMode::LineItems);
    assert_eq!(session.final_amount, Some(59800.0));
    let item = &session.line_items.as_ref().unwrap()[0];
    assert_eq!(item.source_type, CheckoutSessionLineItemSourceType::ProductPrice);
    assert_eq!(item.subtotal, 59800.0);
    assert_eq!(item.catalog, None);
    assert_eq!(session.custom_fields_schema.unwrap()[0].r#type, CheckoutSessionCustomFieldsSchemaType::Text);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "currency": "TRY",
            "line_items": [{ "price_id": "price_test_1", "quantity": 2 }],
            "success_url": "https://example.com/thanks",
            "expires_at": "2026-06-13T09:39:18.120Z",
        })
    );
}

#[tokio::test]
async fn create_sends_a_fixed_amount() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(created(checkout_session())).mount(&server).await;

    let params = CreateCheckoutSessionParams::new(Currency::Usd).amount(2500).customer_id("cus_test_1");
    client(&server).checkout_sessions().create(params).await.unwrap();

    let sent = body(&only_request(&server).await);
    assert_eq!(sent["currency"], "USD");
    assert_eq!(sent["customer_id"], "cus_test_1");
    assert_eq!(sent["amount"].as_f64(), Some(2500.0));
}

#[tokio::test]
async fn retrieve_reads_one_session() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/checkout-sessions/cs_test_1"))
        .respond_with(ok(checkout_session()))
        .mount(&server)
        .await;

    let session = client(&server).checkout_sessions().retrieve("cs_test_1").await.unwrap();
    assert_eq!(session.status, CheckoutSessionStatus::Pending);
    assert_eq!(session.collect_address, CheckoutSessionCollectAddress::None);
    assert_eq!(session.metadata["order_id"], "ORD-42");
    assert_eq!(session.payment, None);
    assert_eq!(session.invoice, None);
    assert_eq!(session.sandbox_mode, Some(true));
}

#[tokio::test]
async fn retrieve_reads_the_invoice_of_an_invoice_session() {
    let server = MockServer::start().await;
    let mut session = checkout_session();
    session["invoice"] = json!({
        "status": "open", "payable": true, "pay_url": "https://pay.hsrcpay.com/i/1", "currency": "TRY",
        "subtotal": 59800, "discount_amount": 0, "tax_amount": 0, "credit_amount": 0, "total": 59800,
        "amount_paid": 0, "amount_due": 59800, "number": "INV-0001", "description": null,
        "billed_to": { "name": "Ada", "email": "ada@example.com" },
        "lines": [{ "type": "subscription", "description": "Pro plan", "amount": 59800, "currency": "TRY" }],
        "public_token": "inv_tok_1",
    });
    Mock::given(method("GET")).respond_with(ok(session)).mount(&server).await;

    let invoice = client(&server).checkout_sessions().retrieve("cs_test_1").await.unwrap().invoice.unwrap();
    assert_eq!(invoice.status, CheckoutSessionInvoiceStatus::Open);
    assert!(invoice.payable);
    assert_eq!(invoice.amount_due, 59800);
    assert_eq!(invoice.lines[0].amount, 59800);
    assert_eq!(invoice.billed_to.unwrap().email.as_deref(), Some("ada@example.com"));
}

#[tokio::test]
async fn list_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/checkout-sessions"))
        .respond_with(page(vec![checkout_session()]))
        .mount(&server)
        .await;

    let sessions = client(&server)
        .checkout_sessions()
        .list(ListCheckoutSessionsParams::new().account_id("ac_test_1"))
        .await
        .unwrap();
    assert_eq!(sessions.data[0].id, "cs_test_1");
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn update_sends_a_put_with_status_and_metadata() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/checkout-sessions/cs_test_1"))
        .respond_with(ok(checkout_session()))
        .mount(&server)
        .await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("order_id".into(), json!("ORD-43"));
    let params = UpdateCheckoutSessionParams::new().status(CheckoutSessionStatus::Cancelled).metadata(metadata);
    client(&server).checkout_sessions().update("cs_test_1", params).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(body(&request), json!({ "status": "CANCELLED", "metadata": { "order_id": "ORD-43" } }));
}

#[tokio::test]
async fn expire_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut expired = checkout_session();
    expired["status"] = json!("EXPIRED");
    Mock::given(method("POST"))
        .and(path("/v1/checkout-sessions/cs_test_1/expire"))
        .respond_with(ok(expired))
        .mount(&server)
        .await;

    let session = client(&server).checkout_sessions().expire("cs_test_1").await.unwrap();
    assert_eq!(session.status, CheckoutSessionStatus::Expired);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn search_sends_q_and_account_and_reads_a_list() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/checkout-sessions/search"))
        .respond_with(ok(json!([checkout_session()])))
        .mount(&server)
        .await;

    let sessions = client(&server)
        .checkout_sessions()
        .search(SearchCheckoutSessionsParams::new("ORD-42", "ac_test_1"))
        .await
        .unwrap();
    assert_eq!(sessions.len(), 1);
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1"), ("q", "ORD-42")]));
}

#[tokio::test]
async fn public_retrieve_by_token_reads_the_hosted_view() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/checkout-sessions/token/cst_test_abc"))
        .respond_with(ok(hosted_session()))
        .mount(&server)
        .await;

    let session = public_client(&server).checkout_sessions().retrieve_by_token("cst_test_abc").await.unwrap();
    let catalog = session.line_items.as_ref().unwrap()[0].catalog.clone().unwrap();
    assert_eq!(catalog.product.unwrap().marketing_features, ["Unlimited seats"]);
    let price = catalog.price.unwrap();
    assert_eq!(price.r#type, ProductDefaultPriceType::Recurring);
    assert_eq!(price.interval, Some(CheckoutSessionLineItemCatalogPriceInterval::Month));
    assert_eq!(session.payment_method_types, Some(vec!["card".to_owned(), "wallet".to_owned()]));
    assert_eq!(session.payment_methods.unwrap()[0].method_key, "card:visa");
    let payment = session.payment.unwrap();
    assert_eq!(payment.id, "pmt_test_1");
    assert_eq!(payment.status, PaymentStatus::RequiresAction);
    assert!(matches!(payment.next_action, Some(PaymentNextAction::Redirect(_))));

    let request = only_request(&server).await;
    assert_eq!(header(&request, "authorization").as_deref(), Some("Bearer pk_test_mock"));
}

#[tokio::test]
async fn public_update_amount_sends_a_patch_once() {
    let server = MockServer::start().await;
    let mut session = hosted_session();
    session["amount_mode"] = json!("CUSTOMER_INPUT");
    session["customer_input_min"] = json!(1000);
    session["customer_entered_amount"] = json!(5000);
    session["final_amount"] = json!(5000);
    Mock::given(method("PATCH"))
        .and(path("/v1/checkout-sessions/token/cst_test_abc/amount"))
        .respond_with(ok(session))
        .mount(&server)
        .await;

    let session = public_client(&server)
        .checkout_sessions()
        .update_amount("cst_test_abc", UpdateCheckoutAmountParams::new(5000))
        .await
        .unwrap();
    assert_eq!(session.customer_entered_amount, Some(5000.0));
    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(body(&request), json!({ "amount": 5000 }));
}

#[tokio::test]
async fn public_update_amount_is_not_retried() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).respond_with(ResponseTemplate::new(503)).mount(&server).await;

    let error = public_client(&server)
        .checkout_sessions()
        .update_amount("cst_test_abc", UpdateCheckoutAmountParams::new(5000))
        .await
        .unwrap_err();
    assert_eq!(error.status(), Some(503));
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn public_prepare_sends_the_payer() {
    let server = MockServer::start().await;
    let mut session = checkout_session();
    session["status"] = json!("PROCESSING");
    session["payment_id"] = json!("pmt_test_1");
    session["payer_email"] = json!("ada@example.com");
    Mock::given(method("POST"))
        .and(path("/v1/checkout-sessions/token/cst_test_abc/prepare"))
        .respond_with(ok(json!({
            "checkout_session": session,
            "payment": { "object": "payment", "id": "pmt_test_1", "status": "REQUIRES_CONFIRMATION", "amount": 59800 },
        })))
        .mount(&server)
        .await;

    let payer = PrepareCheckoutParamsPayer::new().name("Ada Lovelace").email("ada@example.com").billing_address(None);
    let prepared = public_client(&server)
        .checkout_sessions()
        .prepare("cst_test_abc", PrepareCheckoutParams::new().payer(payer))
        .await
        .unwrap();
    assert_eq!(prepared.checkout_session.status, CheckoutSessionStatus::Processing);
    assert_eq!(prepared.payment["id"], "pmt_test_1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({ "payer": { "name": "Ada Lovelace", "email": "ada@example.com", "billing_address": null } })
    );
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = hosted_session();
    newer["status"] = json!("ON_HOLD");
    newer["amount_mode"] = json!("SUBSCRIPTION");
    newer["collect_address"] = json!("SHIPPING");
    newer["after_completion_type"] = json!("APP");
    newer["a_new_field"] = json!({ "x": 1 });
    newer["line_items"][0]["source_type"] = json!("COUPON");
    newer["line_items"][0]["catalog"]["price"]["interval"] = json!("QUARTER");
    newer["custom_fields_schema"][0]["type"] = json!("DATE");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let session = public_client(&server).checkout_sessions().retrieve_by_token("cst_test_abc").await.unwrap();
    assert_eq!(session.status, CheckoutSessionStatus::Unknown("ON_HOLD".into()));
    assert_eq!(session.amount_mode.as_str(), "SUBSCRIPTION");
    assert_eq!(session.collect_address.as_str(), "SHIPPING");
    let item = &session.line_items.unwrap()[0];
    assert_eq!(item.source_type.as_str(), "COUPON");
    assert_eq!(
        item.catalog.as_ref().unwrap().price.as_ref().unwrap().interval,
        Some(CheckoutSessionLineItemCatalogPriceInterval::Unknown("QUARTER".into()))
    );
}
