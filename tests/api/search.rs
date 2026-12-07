use hsrcpay::search::{SearchCategory, SearchParams};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{client, ok, only_request, query};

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
        .query("jane doe", SearchParams::new("ac_test_1", SearchCategory::Customer))
        .await
        .unwrap();
    assert_eq!(hits[0].resource, SearchCategory::Customer);
    assert_eq!(hits[0].id.as_deref(), Some("cus_1"));
    assert_eq!(hits[0].fields["email"], "jane@example.com");
    assert!(hits[0].fields["phone"].is_null());

    let request = only_request(&server).await;
    let expected = [("account_id", "ac_test_1"), ("category", "customer")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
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
        .query("stripe", SearchParams::new("ac_test_1", SearchCategory::PaymentProvider))
        .await
        .unwrap();
    assert_eq!(hits[0].resource, SearchCategory::Unknown("invoice".into()));
    assert_eq!(hits[1].id, None);
    assert_eq!(hits[1].fields["identifier"], "stripe");
}
