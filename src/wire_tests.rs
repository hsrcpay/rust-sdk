//! What actually goes over the wire: headers, retries, timeouts and error mapping, against a local mock server.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wiremock::matchers::{body_json, header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::http::{Call, Request};
use crate::{Client, Error, ErrorKind, Page};

/// A client with a short backoff, so retry tests stay fast.
fn client(server: &MockServer) -> Client {
    Client::builder("sk_test_wire").base_url(server.uri()).retry_delay(Duration::from_millis(5)).build().unwrap()
}

fn ok(data: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "message": "success", "success": true, "data": data }))
}

fn failure(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({
        "message": message,
        "success": false,
        "error": { "code": status, "message": message },
    }))
}

fn get(client: &Client) -> Call<Value> {
    Call::data(client.http(), Request::get(&["v1", "things", "th_1"]))
}

fn post(client: &Client) -> Call<Value> {
    Call::data(client.http(), Request::post(&["v1", "things"]).json(&json!({ "amount": 2500 })))
}

/// A `POST` to an endpoint on which the API honors `Idempotency-Key`.
fn idempotent_post(client: &Client) -> Call<Value> {
    Call::data(
        client.http(),
        Request::post(&["v1", "things", "th_1", "confirm"]).json(&json!({ "amount": 2500 })).honors_idempotency_key(),
    )
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn sends_the_key_the_user_agent_and_the_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/things"))
        .and(header("authorization", "Bearer sk_test_wire"))
        .and(header("accept", "application/json"))
        .and(header("content-type", "application/json"))
        .and(header("user-agent", concat!("hsrcpay-rust/", env!("CARGO_PKG_VERSION"))))
        .and(body_json(json!({ "amount": 2500 })))
        .respond_with(ok(json!({ "id": "th_1" })))
        .expect(1)
        .mount(&server)
        .await;

    let data = post(&client(&server)).await.unwrap();
    assert_eq!(data["id"], "th_1");

    let request = &server.received_requests().await.unwrap()[0];
    assert!(!request.headers.contains_key("idempotency-key"));
}

#[tokio::test]
async fn a_get_has_no_body_and_carries_its_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/things"))
        .and(query_param("page", "2"))
        .and(query_param("include_charges", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "data": [{ "id": "th_1" }], "total": 21, "page": 2, "limit": 20, "pages": 2,
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client(&server);
    let request =
        Request::get(&["v1", "things"]).query(&json!({ "page": 2, "include_charges": true, "include_events": false }));
    let page: Page<Value> = Call::page(client.http(), request).await.unwrap();
    assert_eq!(page.data.len(), 1);
    assert!(!page.has_next());

    let request = &server.received_requests().await.unwrap()[0];
    assert!(request.body.is_empty());
    assert!(!request.headers.contains_key("content-type"));
    assert_eq!(request.url.query(), Some("include_charges=true&page=2"));
}

#[tokio::test]
async fn an_empty_call_ignores_the_body() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE")).respond_with(ResponseTemplate::new(200)).mount(&server).await;

    let client = client(&server);
    Call::empty(client.http(), Request::delete(&["v1", "things", "th_1"])).await.unwrap();
}

#[tokio::test]
async fn a_get_is_retried_until_it_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(failure(503, "busy")).up_to_n_times(2).mount(&server).await;
    Mock::given(method("GET")).respond_with(ok(json!({ "id": "th_1" }))).mount(&server).await;

    assert_eq!(get(&client(&server)).await.unwrap()["id"], "th_1");
    assert_eq!(requests(&server).await, 3);
}

#[tokio::test]
async fn retries_stop_at_the_budget() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(failure(502, "bad gateway")).mount(&server).await;

    let error = get(&client(&server)).await.unwrap_err();
    assert_eq!(error.status(), Some(502));
    assert!(error.is_retryable());
    assert_eq!(requests(&server).await, 3);

    server.reset().await;
    Mock::given(method("GET")).respond_with(failure(502, "bad gateway")).mount(&server).await;
    get(&client(&server)).max_retries(0).await.unwrap_err();
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn statuses_that_cannot_improve_are_returned_at_once() {
    for status in [400, 401, 403, 404, 409, 422, 500] {
        let server = MockServer::start().await;
        Mock::given(method("GET")).respond_with(failure(status, "no")).mount(&server).await;

        let error = get(&client(&server)).await.unwrap_err();
        assert_eq!(error.status(), Some(status));
        assert_eq!(requests(&server).await, 1, "{status}");
    }
}

#[tokio::test]
async fn a_post_is_sent_once() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(failure(503, "busy")).mount(&server).await;

    post(&client(&server)).await.unwrap_err();
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn a_key_does_not_make_a_post_repeatable_where_the_api_ignores_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("idempotency-key", "order-1"))
        .respond_with(failure(503, "busy"))
        .mount(&server)
        .await;

    post(&client(&server)).idempotency_key("order-1").await.unwrap_err();
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn a_post_is_retried_with_a_key_where_the_api_honors_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("idempotency-key", "order-1"))
        .respond_with(failure(504, "slow"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(header_exists("idempotency-key"))
        .respond_with(ok(json!({ "ok": true })))
        .mount(&server)
        .await;

    let client = client(&server);
    assert_eq!(idempotent_post(&client).idempotency_key("order-1").await.unwrap()["ok"], true);
    assert_eq!(requests(&server).await, 2);

    // Without a key the same endpoint is sent once.
    server.reset().await;
    Mock::given(method("POST")).respond_with(failure(504, "slow")).mount(&server).await;
    idempotent_post(&client).await.unwrap_err();
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn a_put_marked_send_once_is_not_repeated() {
    let server = MockServer::start().await;
    Mock::given(method("PUT")).respond_with(failure(503, "busy")).mount(&server).await;

    let client = client(&server);
    let request = Request::put(&["v1", "things"]).json(&json!({})).send_once();
    Call::<Value>::data(client.http(), request).await.unwrap_err();
    assert_eq!(requests(&server).await, 1);

    // An ordinary PUT is repeated.
    server.reset().await;
    Mock::given(method("PUT")).respond_with(failure(503, "busy")).mount(&server).await;
    Call::<Value>::data(client.http(), Request::put(&["v1", "things"]).json(&json!({}))).await.unwrap_err();
    assert_eq!(requests(&server).await, 3);
}

#[tokio::test]
async fn a_bad_idempotency_key_is_rejected_before_sending() {
    let server = MockServer::start().await;
    let error = idempotent_post(&client(&server)).idempotency_key("").await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert_eq!(requests(&server).await, 0);
}

#[tokio::test]
async fn an_empty_id_is_rejected_before_sending() {
    let server = MockServer::start().await;
    let client = client(&server);
    let error = Call::<Value>::data(client.http(), Request::get(&["v1", "things", " "])).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert_eq!(requests(&server).await, 0);
}

#[tokio::test]
async fn retry_after_is_honored() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(failure(429, "Rate limit exceeded").insert_header("retry-after", "0.2"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET")).respond_with(ok(json!({}))).mount(&server).await;

    let started = Instant::now();
    get(&client(&server)).await.unwrap();
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(requests(&server).await, 2);
}

#[tokio::test]
async fn a_long_retry_after_is_reported_instead_of_waited_for() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("retry-after", "600")
                .insert_header("x-request-id", "req_maintenance")
                .set_body_json(json!({
                    "message": "Planned maintenance",
                    "success": false,
                    "error": { "code": 503, "message": "Planned maintenance", "details": { "code": "maintenance" } },
                })),
        )
        .mount(&server)
        .await;

    let started = Instant::now();
    let error = get(&client(&server)).await.unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(requests(&server).await, 1);

    let api = error.as_api().unwrap();
    assert_eq!(api.retry_after, Some(Duration::from_secs(600)));
    assert_eq!(api.error_code.as_deref(), Some("maintenance"));
    assert_eq!(api.request_id.as_deref(), Some("req_maintenance"));
    assert_eq!(error.kind(), ErrorKind::Server);
}

#[tokio::test]
async fn a_slow_reply_times_out_and_is_retried() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(json!({})).set_delay(Duration::from_secs(5))).mount(&server).await;

    let error = get(&client(&server)).timeout(Duration::from_millis(50)).max_retries(1).await.unwrap_err();
    assert!(matches!(error, Error::Timeout(timeout) if timeout == Duration::from_millis(50)));
    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert!(error.is_retryable());
    assert_eq!(requests(&server).await, 2);
}

#[tokio::test]
async fn an_unreachable_host_is_a_network_error() {
    // Port 1 is reserved and nothing listens there.
    let client = Client::builder("sk_test_wire")
        .base_url("http://127.0.0.1:1")
        .retry_delay(Duration::from_millis(1))
        .build()
        .unwrap();
    let error = get(&client).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Network);
    assert!(error.is_retryable());
    assert!(!error.to_string().contains("sk_test_wire"));
}

#[tokio::test]
async fn a_success_body_the_sdk_cannot_read_is_a_response_mismatch() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200).set_body_string("<html>")).mount(&server).await;

    let error = get(&client(&server)).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ResponseMismatch);
    assert!(!error.is_retryable());
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test]
async fn the_base_url_may_carry_a_path_prefix() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy/v1/things/th_1"))
        .respond_with(ok(json!({})))
        .expect(1)
        .mount(&server)
        .await;

    let client = Client::builder("sk_test_wire").base_url(format!("{}/proxy/", server.uri())).build().unwrap();
    get(&client).await.unwrap();
}

#[tokio::test]
async fn calls_can_be_spawned() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ok(json!({ "id": "th_1" }))).mount(&server).await;

    let client = client(&server);
    let data = tokio::spawn(async move { get(&client).await }).await.unwrap().unwrap();
    assert_eq!(data["id"], "th_1");
}
