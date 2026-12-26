//! The behavior every call shares: headers, idempotency keys, retries, errors, pagination and client setup.

use std::time::Duration;

use hsrcpay::payments::{CreatePaymentParams, ListPaymentsParams, RetrievePaymentParams};
use hsrcpay::{API_VERSION, Client, Currency, Error, ErrorKind, KeyKind, PublicClient};
use serde_json::{Value, json};
use wiremock::matchers::{header as header_is, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, failure, header, idempotency_key, legacy_failure, ok, only_request,
    pairs, query, requests,
};

fn payment() -> Value {
    json!({
        "object": "payment",
        "id": "pmt_test_1",
        "account_id": "acc_test_1",
        "amount": 2500,
        "currency": "USD",
        "status": "CREATED",
        "metadata": {},
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:09:18.120Z",
        "preferences": {},
        "refunded_amount": 0,
        "purpose": "payment",
        "wallet_id": null,
        "wallet_amount": 0,
    })
}

fn create() -> CreatePaymentParams {
    CreatePaymentParams::new().amount(2500).currency(Currency::Usd)
}

#[tokio::test]
async fn every_request_carries_the_key_the_api_version_and_the_sdk() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(payment())).mount(&server).await;

    client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(header(&request, "authorization").as_deref(), Some("Bearer sk_test_mock"));
    assert_eq!(header(&request, "hsrcpay-version").as_deref(), Some(API_VERSION));
    assert_eq!(API_VERSION, "2026-12-19");
    assert_eq!(header(&request, "accept").as_deref(), Some("application/json"));
    let user_agent = header(&request, "user-agent").unwrap();
    assert_eq!(user_agent, format!("hsrcpay-rust/{}", hsrcpay::SDK_VERSION));
    assert_eq!(header(&request, "content-type"), None);
}

#[tokio::test]
async fn the_api_version_and_extra_headers_can_be_set() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(payment())).mount(&server).await;

    let client = Client::builder("sk_test_mock")
        .base_url(format!("{}/", server.uri()))
        .api_version("2027-01-01")
        .default_header("X-Team", "billing")
        .build()
        .unwrap();
    client.payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).header("X-Trace", "t1").await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(request.url.path(), "/v1/payments/pmt_test_1");
    assert_eq!(header(&request, "hsrcpay-version").as_deref(), Some("2027-01-01"));
    assert_eq!(header(&request, "x-team").as_deref(), Some("billing"));
    assert_eq!(header(&request, "x-trace").as_deref(), Some("t1"));
}

#[tokio::test]
async fn a_post_gets_a_generated_idempotency_key_and_a_json_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payments")).respond_with(ok(payment())).mount(&server).await;

    client(&server).payments().create(create()).await.unwrap();
    client(&server).payments().create(create()).await.unwrap();

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    for request in &sent {
        assert_generated_idempotency_key(request);
        assert_eq!(header(request, "content-type").as_deref(), Some("application/json"));
        assert_eq!(body(request), json!({ "amount": 2500, "currency": "USD" }));
    }
    assert_ne!(idempotency_key(&sent[0]), idempotency_key(&sent[1]), "every call gets its own key");
}

#[tokio::test]
async fn a_given_idempotency_key_is_sent_as_is() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ok(payment())).mount(&server).await;

    client(&server).payments().create(create()).idempotency_key("order-1042").await.unwrap();
    assert_eq!(idempotency_key(&only_request(&server).await).as_deref(), Some("order-1042"));
}

#[tokio::test]
async fn a_malformed_idempotency_key_is_refused_before_sending() {
    let server = MockServer::start().await;
    for key in [String::new(), " padded".to_owned(), "k".repeat(256), "caf\u{e9}".to_owned()] {
        let error = client(&server).payments().create(create()).idempotency_key(key).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Validation);
    }
    assert!(requests(&server).await.is_empty());
}

#[tokio::test]
async fn a_post_is_retried_with_the_same_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(failure(503, "api_error", "unavailable", "Try again"))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("POST")).respond_with(ok(payment())).mount(&server).await;

    let payment = client(&server).payments().create(create()).await.unwrap();
    assert_eq!(payment.id, "pmt_test_1");

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 3);
    let key = idempotency_key(&sent[0]).unwrap();
    assert!(sent.iter().all(|request| idempotency_key(request).as_deref() == Some(key.as_str())));
}

#[tokio::test]
async fn retries_stop_after_max_retries_and_return_the_last_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(failure(502, "api_error", "bad_gateway", "Upstream")).mount(&server).await;

    let error = client(&server).payments().create(create()).max_retries(1).await.unwrap_err();
    assert_eq!(error.status(), Some(502));
    assert_eq!(error.kind(), ErrorKind::Server);
    assert!(error.is_retryable());
    assert_eq!(requests(&server).await.len(), 2);
}

#[tokio::test]
async fn max_retries_zero_sends_once() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(failure(503, "api_error", "unavailable", "Down")).mount(&server).await;

    let client = Client::builder("sk_test_mock").base_url(server.uri()).max_retries(0).build().unwrap();
    let error = client.payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap_err();
    assert_eq!(error.status(), Some(503));
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn a_get_is_retried_on_429_and_honors_a_short_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(failure(429, "rate_limit_error", "rate_limited", "Slow down").insert_header("retry-after", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET")).respond_with(ok(payment())).mount(&server).await;

    client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap();
    assert_eq!(requests(&server).await.len(), 2);
}

#[tokio::test]
async fn a_long_retry_after_is_returned_instead_of_waited_for() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(failure(429, "rate_limit_error", "rate_limited", "Slow down").insert_header("retry-after", "30"))
        .mount(&server)
        .await;

    let error = client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::RateLimited);
    assert_eq!(error.as_api().unwrap().retry_after, Some(Duration::from_secs(30)));
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn a_4xx_answer_is_never_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(failure(400, "invalid_request_error", "parameter_invalid", "amount is invalid"))
        .mount(&server)
        .await;

    let error = client(&server).payments().create(create()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert!(!error.is_retryable());
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn a_patch_without_idempotency_is_sent_once() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).respond_with(failure(503, "api_error", "unavailable", "Down")).mount(&server).await;

    let error = client(&server)
        .customers()
        .update("cus_test_1", hsrcpay::customers::UpdateCustomerParams::new().name(Some("Ada".into())))
        .await
        .unwrap_err();
    assert_eq!(error.status(), Some(503));
    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
}

#[tokio::test]
async fn the_error_envelope_is_read_into_the_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(402).insert_header("x-request-id", "req_header").set_body_json(json!({
            "error": {
                "type": "card_error", "code": "card_declined", "message": "Your card was declined.",
                "param": "payment_method", "request_id": "req_body",
            },
        })))
        .mount(&server)
        .await;

    let error = client(&server).payments().create(create()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.error_code(), Some("card_declined"));
    assert_eq!(error.request_id(), Some("req_body"));
    let api = error.as_api().unwrap();
    assert_eq!(api.status, 402);
    assert_eq!(api.r#type.as_deref(), Some("card_error"));
    assert_eq!(api.param.as_deref(), Some("payment_method"));
    assert_eq!(api.message, "Your card was declined.");
    assert_eq!(api.body.as_ref().unwrap()["error"]["code"], "card_declined");
    assert_eq!(error.to_string(), "Your card was declined. (402, card_declined, request req_body)");
}

#[tokio::test]
async fn an_older_error_answer_is_still_read() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            legacy_failure(409, "Payment is not capturable", Some("invalid_state"))
                .insert_header("x-request-id", "req_header"),
        )
        .mount(&server)
        .await;

    let error = client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(error.error_code(), Some("invalid_state"));
    assert_eq!(error.request_id(), Some("req_header"));
    assert_eq!(error.as_api().unwrap().message, "Payment is not capturable");
    assert_eq!(error.as_api().unwrap().details, Some(json!({ "code": "invalid_state" })));
}

#[tokio::test]
async fn a_non_json_error_keeps_a_snippet_of_the_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500).set_body_string("<html>upstream crashed</html>"))
        .mount(&server)
        .await;

    let error = client(&server)
        .payments()
        .retrieve("pmt_test_1", RetrievePaymentParams::new())
        .max_retries(0)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Server);
    let api = error.as_api().unwrap();
    assert_eq!(api.message, "<html>upstream crashed</html>");
    assert_eq!(api.body, None);
}

#[tokio::test]
async fn statuses_map_to_kinds() {
    let server = MockServer::start().await;
    let cases = [
        (400, ErrorKind::InvalidRequest),
        (401, ErrorKind::Authentication),
        (403, ErrorKind::Permission),
        (404, ErrorKind::NotFound),
        (409, ErrorKind::Conflict),
        (422, ErrorKind::InvalidRequest),
        (429, ErrorKind::RateLimited),
        (500, ErrorKind::Server),
        (503, ErrorKind::Server),
    ];
    for (status, kind) in cases {
        server.reset().await;
        Mock::given(method("GET")).respond_with(failure(status, "error", "code", "message")).mount(&server).await;
        let error = client(&server)
            .payments()
            .retrieve("pmt_test_1", RetrievePaymentParams::new())
            .max_retries(0)
            .await
            .unwrap_err();
        assert_eq!(error.kind(), kind, "{status}");
        assert_eq!(error.is_retryable(), [429, 502, 503, 504].contains(&status), "{status}");
    }
}

#[tokio::test]
async fn a_2xx_body_that_does_not_match_is_a_decode_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(json!({ "id": 5 }))).mount(&server).await;

    let error = client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap_err();
    assert!(matches!(error, Error::Decode(_)));
    assert_eq!(error.kind(), ErrorKind::ResponseMismatch);
    assert!(!error.is_retryable());
}

#[tokio::test]
async fn a_slow_answer_times_out() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(payment()).set_delay(Duration::from_millis(500))).mount(&server).await;

    let error = client(&server)
        .payments()
        .retrieve("pmt_test_1", RetrievePaymentParams::new())
        .timeout(Duration::from_millis(50))
        .max_retries(0)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Timeout(_)));
    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert!(error.is_retryable());
}

#[tokio::test]
async fn an_unreachable_server_is_a_network_error() {
    let client = Client::builder("sk_test_mock")
        .base_url("http://127.0.0.1:9")
        .retry_delay(Duration::from_millis(1))
        .build()
        .unwrap();
    let error = client.payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap_err();
    assert!(matches!(error, Error::Connection(_)));
    assert_eq!(error.kind(), ErrorKind::Network);
    assert!(error.is_retryable());
}

#[tokio::test]
async fn ids_are_encoded_and_an_empty_id_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(payment())).mount(&server).await;

    client(&server).payments().retrieve("pmt/../x", RetrievePaymentParams::new()).await.unwrap();
    let request = only_request(&server).await;
    assert_eq!(request.url.path(), "/v1/payments/pmt%2F..%2Fx");

    let error = client(&server).payments().retrieve("  ", RetrievePaymentParams::new()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert_eq!(requests(&server).await.len(), 1, "nothing more was sent");
}

#[tokio::test]
async fn with_response_returns_the_status_headers_and_request_id() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(crate::common::created(payment()).insert_header("x-request-id", "req_42"))
        .mount(&server)
        .await;

    let response = client(&server).payments().create(create()).with_response().await.unwrap();
    assert_eq!(response.status, 201);
    assert_eq!(response.request_id.as_deref(), Some("req_42"));
    assert_eq!(response.headers["x-request-id"], "req_42");
    assert_eq!(response.data.id, "pmt_test_1");
}

#[tokio::test]
async fn paginate_walks_every_page() {
    let server = MockServer::start().await;
    let page_of = |page: u64, ids: &[&str]| {
        let items: Vec<Value> = ids
            .iter()
            .map(|id| {
                let mut item = payment();
                item["id"] = json!(id);
                item
            })
            .collect();
        ResponseTemplate::new(200).set_body_json(json!({
            "data": items, "total": 3, "page": page, "limit": 2, "pages": 2,
        }))
    };
    Mock::given(method("GET"))
        .and(path("/v1/payments"))
        .and(wiremock::matchers::query_param("page", "2"))
        .respond_with(page_of(2, &["pmt_3"]))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/payments"))
        .respond_with(page_of(1, &["pmt_1", "pmt_2"]))
        .mount(&server)
        .await;

    let params = ListPaymentsParams::new().customer_id("cus_1");
    let ids: Vec<String> =
        client(&server).payments().list(params).paginate().collect().await.unwrap().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["pmt_1", "pmt_2", "pmt_3"]);

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    assert_eq!(query(&sent[0]), pairs(&[("customer_id", "cus_1")]));
    assert_eq!(query(&sent[1]), pairs(&[("customer_id", "cus_1"), ("page", "2")]));
}

#[tokio::test]
async fn paginate_stops_at_the_first_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(failure(401, "authentication_error", "invalid_key", "Bad key"))
        .mount(&server)
        .await;

    let mut items = client(&server).payments().list(ListPaymentsParams::new()).paginate();
    let error = items.next().await.unwrap().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Authentication);
    assert!(items.next().await.is_none());
}

#[test]
fn keys_are_checked_when_the_client_is_built() {
    assert_eq!(Client::new("").unwrap_err().kind(), ErrorKind::Validation);
    assert_eq!(Client::new("not-a-key").unwrap_err().kind(), ErrorKind::Validation);
    let error = Client::new("pk_test_123").unwrap_err();
    assert!(error.to_string().contains("PublicClient"), "{error}");
    assert!(PublicClient::new("sk_test_123").is_err());
    assert!(Client::builder("sk_test_123").timeout(Duration::ZERO).build().is_err());

    assert!(Client::new("sk_test_123").unwrap().is_test_mode());
    assert!(!Client::new("sk_live_123").unwrap().is_test_mode());
    assert!(PublicClient::new("pk_test_123").unwrap().is_test_mode());
    assert_eq!(KeyKind::detect("sk_live_1"), Some(KeyKind::Secret));
    assert_eq!(KeyKind::detect("pk_live_1"), Some(KeyKind::Publishable));
    assert_eq!(KeyKind::detect("whsec_1"), None);
    assert!(hsrcpay::is_test_key("sk_test_1"));
}

#[test]
fn the_debug_output_of_a_client_and_a_call_hides_the_key_and_the_body() {
    let client = Client::new("sk_test_secret_value").unwrap();
    assert!(!format!("{client:?}").contains("secret_value"));
    let call = client
        .payments()
        .create(create().metadata(serde_json::Map::from_iter([("note".to_owned(), json!("private"))])));
    let debug = format!("{call:?}");
    assert!(debug.contains("/v1/payments"), "{debug}");
    assert!(!debug.contains("private"), "{debug}");
}

#[test]
fn generated_idempotency_keys_are_unique() {
    let key = hsrcpay::new_idempotency_key();
    assert!(key.starts_with("hsrc_"));
    assert_ne!(key, hsrcpay::new_idempotency_key());
}

#[tokio::test]
async fn the_server_must_receive_the_api_version_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header_is("Hsrcpay-Version", "2026-12-19"))
        .respond_with(ok(payment()))
        .mount(&server)
        .await;
    client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap();
}
