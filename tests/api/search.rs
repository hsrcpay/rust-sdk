use hsrcpay::search::QuerySearchParams;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, pairs, query};

#[tokio::test]
async fn query_sends_the_text_in_the_path_and_the_scope_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/search/jane%20doe"))
        .respond_with(ok(json!([{
            "resource": "customer",
            "id": "cus_1",
            "name": "Jane Doe",
            "email": "jane@example.com",
            "phone": null,
        }])))
        .mount(&server)
        .await;

    let hits = client(&server)
        .search()
        .query("jane doe", QuerySearchParams::new("ac_test_1").category("customer"))
        .await
        .unwrap();
    assert_eq!(hits[0]["resource"], "customer");
    assert_eq!(hits[0]["id"], "cus_1");
    assert_eq!(hits[0]["email"], "jane@example.com");
    assert!(hits[0]["phone"].is_null());

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1"), ("category", "customer")]));
}

#[tokio::test]
async fn a_text_with_a_slash_stays_one_path_segment() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/search/a%2Fb")).respond_with(ok(json!([]))).mount(&server).await;

    let hits = client(&server).search().query("a/b", QuerySearchParams::new("ac_test_1")).await.unwrap();
    assert!(hits.is_empty());
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "ac_test_1")]));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok(json!([
            { "resource": "invoice", "id": "in_1", "number": "A-1" },
            { "resource": "payment_provider", "identifier": "stripe", "name": "Stripe" },
        ])))
        .mount(&server)
        .await;

    let hits = client(&server)
        .search()
        .query("stripe", QuerySearchParams::new("ac_test_1").category("payment_provider"))
        .await
        .unwrap();
    assert_eq!(hits[0]["resource"], "invoice");
    assert_eq!(hits[1]["identifier"], "stripe");
}
