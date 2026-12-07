use hsrcpay::Currency;
use hsrcpay::checkout_sessions::{AfterCompletionType, AmountMode, CustomFieldType};
use hsrcpay::payment_links::{
    CreatePaymentLink, ListPaymentLinks, OpenPaymentLink, PaymentLinkStatus, UpdatePaymentLink,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::checkout_sessions::checkout_session;
use crate::common::{body, client, created, ok, only_request, page, query};

fn payment_link() -> Value {
    json!({
        "object": "payment_link",
        "id": "plink_test_1",
        "account_id": "ac_test_1",
        "name": "Donation",
        "status": "ACTIVE",
        "currency": "TRY",
        "amount_mode": "CUSTOMER_INPUT",
        "fixed_amount": null,
        "customer_input_min": 1000,
        "customer_input_max": 500000,
        "customer_input_preset": 5000,
        "collect_address": "BILLING",
        "collect_phone": true,
        "after_completion_type": "REDIRECT",
        "after_completion_url": "https://example.com/thanks",
        "after_completion_message": null,
        "expires_at": null,
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "line_items": [{
            "object": "payment_link_line_item",
            "id": "plli_test_1",
            "payment_link_id": "plink_test_1",
            "product_id": null,
            "price_id": null,
            "name": "Donation",
            "description": null,
            "unit_amount": 5000,
            "currency": "TRY",
            "quantity": 1,
            "display_order": 0,
            "created_at": "2026-06-13T09:09:18.120Z",
        }],
        "custom_fields": [{
            "object": "payment_link_custom_field",
            "id": "plcf_test_1",
            "payment_link_id": "plink_test_1",
            "key": "note",
            "label": "Note",
            "type": "TEXT",
            "required": false,
            "placeholder": null,
            "display_order": 0,
        }],
    })
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn create_sends_amounts_as_strings() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-links"))
        .respond_with(created(payment_link()))
        .mount(&server)
        .await;

    let params = CreatePaymentLink::new("Donation", Currency::Try, AmountMode::CustomerInput)
        .account_id("ac_test_1")
        .customer_input_min(1000i64)
        .customer_input_max(500000i64)
        .customer_input_preset(5000i64)
        .collect_phone(true)
        .after_completion_type(AfterCompletionType::Redirect)
        .after_completion_url("https://example.com/thanks");
    let link = client(&server).payment_links().create(params).await.unwrap();
    assert_eq!(link.customer_input_max, Some(500000));
    assert_eq!(link.fixed_amount, None);
    assert_eq!(link.custom_fields.unwrap()[0].r#type, CustomFieldType::Text);
    assert_eq!(link.line_items.unwrap()[0].unit_amount, 5000);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "name": "Donation",
            "currency": "TRY",
            "amount_mode": "CUSTOMER_INPUT",
            "customer_input_min": "1000",
            "customer_input_max": "500000",
            "customer_input_preset": "5000",
            "collect_phone": true,
            "after_completion_type": "REDIRECT",
            "after_completion_url": "https://example.com/thanks",
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_link() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-links/plink_test_1"))
        .respond_with(ok(payment_link()))
        .mount(&server)
        .await;

    let link = client(&server).payment_links().retrieve("plink_test_1").await.unwrap();
    assert_eq!(link.status, PaymentLinkStatus::Active);
    assert_eq!(link.amount_mode, AmountMode::CustomerInput);
    assert_eq!(link.expires_at, None);
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-links"))
        .respond_with(page(vec![payment_link()]))
        .mount(&server)
        .await;

    let links = client(&server)
        .payment_links()
        .list(ListPaymentLinks::new().account_id("ac_test_1").limit(5u32))
        .await
        .unwrap();
    assert_eq!(links.data[0].name, "Donation");
    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1"), ("limit", "5")]));
}

#[tokio::test]
async fn update_sends_the_patch() {
    let server = MockServer::start().await;
    let mut inactive = payment_link();
    inactive["status"] = json!("INACTIVE");
    Mock::given(method("PATCH"))
        .and(path("/v1/payment-links/plink_test_1"))
        .respond_with(ok(inactive))
        .mount(&server)
        .await;

    let params = UpdatePaymentLink::new().status(PaymentLinkStatus::Inactive).fixed_amount(29900i64).expires_at(None);
    let link = client(&server).payment_links().update("plink_test_1", params).await.unwrap();
    assert_eq!(link.status, PaymentLinkStatus::Inactive);
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "status": "INACTIVE", "fixed_amount": "29900", "expires_at": null }));
}

#[tokio::test]
async fn archive_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut archived = payment_link();
    archived["status"] = json!("ARCHIVED");
    Mock::given(method("POST"))
        .and(path("/v1/payment-links/plink_test_1/archive"))
        .respond_with(ok(archived))
        .mount(&server)
        .await;

    let link = client(&server).payment_links().archive("plink_test_1").await.unwrap();
    assert_eq!(link.status, PaymentLinkStatus::Archived);
    let request = only_request(&server).await;
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn open_returns_the_session_and_the_redirect() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payment-links/plink_test_1/open"))
        .respond_with(ok(json!({
            "checkout_session": checkout_session(),
            "redirect_url": "https://checkout.hsrcpay.com/cst_test_abc?pk=pk_test_1",
        })))
        .mount(&server)
        .await;

    let opened = client(&server)
        .payment_links()
        .open("plink_test_1", OpenPaymentLink::new().checkout_base_url("https://checkout.example.com"))
        .await
        .unwrap();
    assert_eq!(opened.checkout_session.token, "cst_test_abc");
    assert!(opened.redirect_url.contains("cst_test_abc"));
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({ "checkout_base_url": "https://checkout.example.com" }));
}

#[tokio::test]
async fn open_without_params_sends_an_empty_object() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ok(json!({
            "checkout_session": checkout_session(),
            "redirect_url": "https://checkout.hsrcpay.com/cst_test_abc",
        })))
        .mount(&server)
        .await;

    client(&server).payment_links().open("plink_test_1", OpenPaymentLink::new()).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(body(&request), json!({}));
}

#[tokio::test]
async fn stats_reads_string_amounts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payment-links/plink_test_1/stats"))
        .respond_with(ok(json!({
            "object": "payment_link_stats",
            "payment_link_id": "plink_test_1",
            "total_payments": 4,
            "successful_payments": 3,
            "failed_payments": 1,
            "pending_payments": 0,
            "success_rate": 0.75,
            "revenue_by_currency": [{ "currency": "TRY", "amount_minor": "89700" }],
            "recent_payments": [{
                "id": "pmt_test_1",
                "amount_minor": "29900",
                "currency": "TRY",
                "status": "SUCCEEDED",
                "checkout_session_id": "cs_test_1",
                "customer_label": null,
                "created_at": "2026-06-13T09:09:18.120Z",
            }],
        })))
        .mount(&server)
        .await;

    let stats = client(&server).payment_links().stats("plink_test_1").await.unwrap();
    assert_eq!(stats.successful_payments, 3);
    assert_eq!(stats.success_rate, 0.75);
    assert_eq!(stats.revenue_by_currency[0].amount_minor, 89700);
    assert_eq!(stats.recent_payments[0].amount_minor, 29900);
    assert_eq!(stats.recent_payments[0].customer_label, None);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = payment_link();
    newer["status"] = json!("PAUSED");
    newer["amount_mode"] = json!("TIERED");
    newer["currency"] = json!("JPY");
    newer["a_new_field"] = json!([]);
    newer["custom_fields"][0]["type"] = json!("DATE");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let link = client(&server).payment_links().retrieve("plink_test_1").await.unwrap();
    assert_eq!(link.status, PaymentLinkStatus::Unknown("PAUSED".into()));
    assert_eq!(link.amount_mode.as_str(), "TIERED");
    assert_eq!(link.custom_fields.unwrap()[0].r#type.as_str(), "DATE");
}
