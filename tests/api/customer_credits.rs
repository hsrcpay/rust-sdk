use hsrcpay::Currency;
use hsrcpay::customer_credits::{
    AdjustCustomerCreditParams, ApplyCustomerCreditParams, CustomerCreditBalanceParams,
    CustomerCreditTransactionReason, IssueCustomerCreditParams, ListCustomerCreditTransactionsParams,
    ListCustomerCreditTransactionsParamsType,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{assert_generated_idempotency_key, body, client, ok, only_request, page, pairs, query};

fn balance() -> Value {
    json!({
        "id": "ccb_test_1",
        "customer_id": "cus_test_1",
        "currency": "TRY",
        "amount": "5000",
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
    })
}

fn transaction() -> Value {
    json!({
        "id": "cct_test_1",
        "customer_id": "cus_test_1",
        "credit_balance_id": "ccb_test_1",
        "currency": "TRY",
        "amount": "-2000",
        "type": "APPLY",
        "reason": null,
        "subscription_change_id": null,
        "invoice_id": "inv_test_1",
        "invoice_line_item_id": "ili_test_1",
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
    })
}

#[tokio::test]
async fn balance_reads_every_currency() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credits/balance"))
        .respond_with(ok(json!([balance()])))
        .mount(&server)
        .await;

    let balances =
        client(&server).customers().credits().balance("cus_test_1", CustomerCreditBalanceParams::new()).await.unwrap();
    assert_eq!(balances[0].amount, "5000");
    assert_eq!(balances[0].currency, Currency::Try);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn balance_sends_the_currency() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credits/balance"))
        .respond_with(ok(json!([balance()])))
        .mount(&server)
        .await;

    let params = CustomerCreditBalanceParams::new().currency(Currency::Try);
    client(&server).customers().credits().balance("cus_test_1", params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("currency", "TRY")]));
}

#[tokio::test]
async fn transactions_send_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credits/transactions"))
        .respond_with(page(vec![transaction()]))
        .mount(&server)
        .await;

    let params = ListCustomerCreditTransactionsParams::new()
        .currency(Currency::Try)
        .r#type(ListCustomerCreditTransactionsParamsType::Apply);
    let transactions = client(&server).customers().credits().transactions("cus_test_1", params).await.unwrap();
    assert_eq!(transactions.data[0].r#type, ListCustomerCreditTransactionsParamsType::Apply);
    assert_eq!(transactions.data[0].invoice_id.as_deref(), Some("inv_test_1"));

    assert_eq!(query(&only_request(&server).await), pairs(&[("currency", "TRY"), ("type", "APPLY")]));
}

#[tokio::test]
async fn issue_sends_the_credit() {
    let server = MockServer::start().await;
    let mut issued = transaction();
    issued["amount"] = json!("5000");
    issued["type"] = json!("ISSUE");
    issued["reason"] = json!("MANUAL");
    issued["invoice_id"] = json!(null);
    issued["invoice_line_item_id"] = json!(null);
    issued["metadata"] = json!({ "ticket": "SUP-311" });
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/credits/issue"))
        .respond_with(ok(issued))
        .mount(&server)
        .await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("ticket".into(), json!("SUP-311"));
    let params =
        IssueCustomerCreditParams::new(Currency::Try, 5000, CustomerCreditTransactionReason::Manual).metadata(metadata);
    let transaction = client(&server).customers().credits().issue("cus_test_1", params).await.unwrap();
    assert_eq!(transaction.amount, "5000");
    assert_eq!(transaction.reason, Some(CustomerCreditTransactionReason::Manual));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({ "currency": "TRY", "amount": 5000, "reason": "MANUAL", "metadata": { "ticket": "SUP-311" } })
    );
}

#[tokio::test]
async fn apply_sends_the_invoice() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/credits/apply"))
        .respond_with(ok(transaction()))
        .mount(&server)
        .await;

    let transaction = client(&server)
        .customers()
        .credits()
        .apply("cus_test_1", ApplyCustomerCreditParams::new("inv_test_1").max_amount(2000))
        .await
        .unwrap();
    assert_eq!(transaction.amount, "-2000");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "invoice_id": "inv_test_1", "max_amount": 2000 }));
}

#[tokio::test]
async fn adjust_sends_a_signed_amount() {
    let server = MockServer::start().await;
    let mut adjusted = transaction();
    adjusted["amount"] = json!("-500");
    adjusted["type"] = json!("ADJUST");
    adjusted["reason"] = json!("MANUAL");
    Mock::given(method("POST"))
        .and(path("/v1/customers/cus_test_1/credits/adjust"))
        .respond_with(ok(adjusted))
        .mount(&server)
        .await;

    let transaction = client(&server)
        .customers()
        .credits()
        .adjust("cus_test_1", AdjustCustomerCreditParams::new(Currency::Try, -500))
        .await
        .unwrap();
    assert_eq!(transaction.amount, "-500");
    assert_eq!(transaction.r#type, ListCustomerCreditTransactionsParamsType::Adjust);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "currency": "TRY", "amount": -500 }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = transaction();
    newer["type"] = json!("EXPIRE");
    newer["reason"] = json!("EXPIRY");
    newer["a_new_field"] = json!(1);
    Mock::given(method("GET")).respond_with(page(vec![newer])).mount(&server).await;

    let transactions = client(&server)
        .customers()
        .credits()
        .transactions("cus_test_1", ListCustomerCreditTransactionsParams::new())
        .await
        .unwrap();
    assert_eq!(transactions.data[0].r#type, ListCustomerCreditTransactionsParamsType::Unknown("EXPIRE".into()));
    assert_eq!(transactions.data[0].reason, Some(CustomerCreditTransactionReason::Unknown("EXPIRY".into())));
}
