use hsrcpay::Currency;
use hsrcpay::customer_credits::{
    AdjustCustomerCredit, ApplyCustomerCredit, CustomerCreditReason, CustomerCreditTransactionType,
    IssueCustomerCredit, ListCreditBalances, ListCreditTransactions,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, ok, only_request, page, query};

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

    let balances = client(&server).customers().credits().balance("cus_test_1").await.unwrap();
    assert_eq!(balances[0].amount, 5000);
    assert_eq!(balances[0].currency, Currency::Try);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn balance_with_sends_the_currency() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credits/balance"))
        .respond_with(ok(json!([balance()])))
        .mount(&server)
        .await;

    client(&server)
        .customers()
        .credits()
        .balance_with("cus_test_1", ListCreditBalances::new().currency(Currency::Try))
        .await
        .unwrap();
    assert_eq!(query(&only_request(&server).await), [("currency".to_owned(), "TRY".to_owned())]);
}

#[tokio::test]
async fn transactions_send_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/customers/cus_test_1/credits/transactions"))
        .respond_with(page(vec![transaction()]))
        .mount(&server)
        .await;

    let params =
        ListCreditTransactions::new().currency(Currency::Try).r#type(CustomerCreditTransactionType::Apply).page(2u32);
    let transactions = client(&server).customers().credits().transactions("cus_test_1", params).await.unwrap();
    let transaction = &transactions.data[0];
    assert_eq!(transaction.amount, -2000);
    assert_eq!(transaction.r#type, CustomerCreditTransactionType::Apply);
    assert_eq!(transaction.reason, None);
    assert_eq!(transaction.invoice_id.as_deref(), Some("inv_test_1"));

    let expected = [("currency", "TRY"), ("page", "2"), ("type", "APPLY")];
    assert_eq!(query(&only_request(&server).await), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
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
    let params = IssueCustomerCredit::new(Currency::Try, 5000, CustomerCreditReason::Manual).metadata(metadata);
    let transaction = client(&server).customers().credits().issue("cus_test_1", params).await.unwrap();
    assert_eq!(transaction.amount, 5000);
    assert_eq!(transaction.reason, Some(CustomerCreditReason::Manual));

    assert_eq!(
        body(&only_request(&server).await),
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
        .apply("cus_test_1", ApplyCustomerCredit::new("inv_test_1").max_amount(2000))
        .await
        .unwrap();
    assert_eq!(transaction.amount, -2000);

    assert_eq!(body(&only_request(&server).await), json!({ "invoice_id": "inv_test_1", "max_amount": 2000 }));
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
        .adjust("cus_test_1", AdjustCustomerCredit::new(Currency::Try, -500))
        .await
        .unwrap();
    assert_eq!(transaction.amount, -500);
    assert_eq!(transaction.r#type, CustomerCreditTransactionType::Adjust);

    assert_eq!(body(&only_request(&server).await), json!({ "currency": "TRY", "amount": -500 }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = transaction();
    newer["type"] = json!("EXPIRE");
    newer["reason"] = json!("GOODWILL");
    newer["amount"] = json!(-2000);
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(page(vec![newer])).mount(&server).await;

    let transactions =
        client(&server).customers().credits().transactions("cus_test_1", ListCreditTransactions::new()).await.unwrap();
    let transaction = &transactions.data[0];
    assert_eq!(transaction.r#type, CustomerCreditTransactionType::Unknown("EXPIRE".into()));
    assert_eq!(transaction.reason, Some(CustomerCreditReason::Unknown("GOODWILL".into())));
    assert_eq!(transaction.amount, -2000);
}
