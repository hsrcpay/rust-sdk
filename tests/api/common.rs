//! Helpers shared by the resource tests.
#![allow(dead_code)]

use std::time::Duration;

use serde_json::{Value, json};
use wiremock::{MockServer, Request, ResponseTemplate};

/// A secret-key client that talks to the mock server.
pub fn client(server: &MockServer) -> hsrcpay::Client {
    hsrcpay::Client::builder("sk_test_mock")
        .base_url(server.uri())
        .retry_delay(Duration::from_millis(1))
        .build()
        .unwrap()
}

/// A publishable-key client that talks to the mock server.
pub fn public_client(server: &MockServer) -> hsrcpay::PublicClient {
    hsrcpay::PublicClient::builder("pk_test_mock")
        .base_url(server.uri())
        .retry_delay(Duration::from_millis(1))
        .build()
        .unwrap()
}

/// The success envelope around `data`.
pub fn ok(data: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "message": "success", "success": true, "data": data }))
}

/// The success envelope of a create route.
pub fn created(data: Value) -> ResponseTemplate {
    ResponseTemplate::new(201).set_body_json(json!({ "message": "success", "success": true, "data": data }))
}

/// One page of a list endpoint.
pub fn page(items: Vec<Value>) -> ResponseTemplate {
    let total = items.len();
    ResponseTemplate::new(200).set_body_json(json!({
        "message": "success", "success": true, "data": items, "total": total, "page": 1, "limit": 20, "pages": 1,
    }))
}

/// The standard error envelope, with an optional machine-readable `details.code`.
pub fn failure(status: u16, message: &str, code: Option<&str>) -> ResponseTemplate {
    let details = code.map(|code| json!({ "code": code }));
    ResponseTemplate::new(status).set_body_json(json!({
        "message": message,
        "success": false,
        "error": { "code": status, "message": message, "details": details },
    }))
}

/// The only request the server received.
pub async fn only_request(server: &MockServer) -> Request {
    let mut requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1, "expected exactly one request");
    requests.remove(0)
}

/// The JSON body of a request.
pub fn body(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

/// The query of a request as sorted `key=value` pairs.
pub fn query(request: &Request) -> Vec<(String, String)> {
    let mut pairs: Vec<_> =
        request.url.query_pairs().map(|(key, value)| (key.into_owned(), value.into_owned())).collect();
    pairs.sort();
    pairs
}
