//! The examples of README.md, kept here so that they always compile against the SDK.
//! README.md is not a doctest; change both together.

use std::time::Duration;

use hsrcpay::customers::ListCustomersParams;
use hsrcpay::payments::{
    ConfirmPaymentParams, ConfirmPaymentParamsPaymentMethod, ConfirmPaymentParamsPaymentMethod1,
    ConfirmPaymentParamsPaymentMethod1Data, ConfirmPaymentParamsPaymentMethod1Data1,
    ConfirmPaymentParamsPaymentMethod1Type, CreatePaymentParams, RetrievePaymentParams,
};
use hsrcpay::webhooks::{WebhookEvent, construct_event};
use hsrcpay::{Client, Currency, ErrorKind};

async fn quick_start(client: Client) -> Result<(), hsrcpay::Error> {
    let payment = client.payments().create(CreatePaymentParams::new().amount(2500).currency(Currency::Usd)).await?;

    let card =
        ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030").cvv("123");
    let method =
        ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(ConfirmPaymentParamsPaymentMethod1::new(
            ConfirmPaymentParamsPaymentMethod1Type::Card,
            ConfirmPaymentParamsPaymentMethod1Data::ConfirmPaymentParamsPaymentMethod1Data1(card),
        ));
    let confirmed = client
        .payments()
        .confirm(&payment.id, ConfirmPaymentParams::new().payment_method(method))
        .idempotency_key(format!("confirm-{}", payment.id))
        .await?;

    println!("{} is {}", confirmed.payment.id, confirmed.payment.status);
    assert!(confirmed.confirm_result.ok);
    Ok(())
}

fn builder() -> Result<Client, hsrcpay::Error> {
    hsrcpay::Client::builder("sk_test_readme").timeout(Duration::from_secs(20)).max_retries(3).build()
}

async fn per_call_options(client: &Client) -> Result<(), hsrcpay::Error> {
    let payment = client
        .payments()
        .retrieve("pmt_1", RetrievePaymentParams::new().include_charges(true))
        .timeout(Duration::from_secs(5))
        .max_retries(0)
        .await?;
    println!("{}", payment.status);
    Ok(())
}

async fn pagination(client: &Client) -> Result<Vec<String>, hsrcpay::Error> {
    let mut ids = Vec::new();
    let mut customers = client.customers().list(ListCustomersParams::new()).paginate();
    while let Some(customer) = customers.next().await {
        ids.push(customer?.id);
    }
    Ok(ids)
}

async fn errors(client: &Client) -> &'static str {
    match client.payments().retrieve("pmt_1", RetrievePaymentParams::new()).await {
        Ok(_) => "ok",
        Err(error) if error.kind() == ErrorKind::NotFound => "not found",
        Err(error) if error.is_retryable() => "retry",
        Err(error) => {
            let _ = (error.request_id(), error.error_code());
            "other"
        }
    }
}

fn webhooks(body: &[u8], signature: Option<&str>, webhook_secret: &str) -> Result<String, hsrcpay::Error> {
    let event: WebhookEvent = construct_event(body, signature, &[webhook_secret], None)?;
    Ok(format!("event {}: {}", event.id, event.data))
}

#[tokio::test]
async fn the_readme_examples_run() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer};

    let server = MockServer::start().await;
    let client = crate::common::client(&server);
    let payment = crate::payments::payment();
    Mock::given(method("POST"))
        .and(path("/v1/payments"))
        .respond_with(crate::common::created(payment.clone()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(crate::common::ok(serde_json::json!({
            "payment": payment,
            "confirmResult": { "ok": true, "results": [] }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_1"))
        .respond_with(crate::common::ok(payment.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/customers"))
        .respond_with(crate::common::page(vec![crate::customers::customer()]))
        .mount(&server)
        .await;

    quick_start(client.clone()).await.unwrap();
    per_call_options(&client).await.unwrap();
    assert_eq!(errors(&client).await, "ok");
    assert!(builder().is_ok());

    let requests = server.received_requests().await.unwrap();
    let confirm = requests.iter().find(|r| r.url.path().ends_with("/confirm")).unwrap();
    assert_eq!(confirm.headers.get("Idempotency-Key").unwrap(), "confirm-pmt_test_1");

    assert_eq!(pagination(&client).await.unwrap(), vec!["cus_test_1".to_string()]);

    let body = br#"{"id":"evt_1","type":"payment.succeeded","data":{"id":"pmt_1"}}"#;
    let signature =
        crate::webhooks::timestamped("whsec_readme", crate::webhooks::now(), std::str::from_utf8(body).unwrap());
    let text = webhooks(body, Some(&signature), "whsec_readme").unwrap();
    assert!(text.starts_with("event evt_1: "));
}
