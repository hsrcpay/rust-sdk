use hsrcpay::meters::{
    CreateMeter, IngestMeterEvents, ListMeterEventSummaries, ListMeters, MeterAggregation, MeterEvent,
    MeterEventIngestStatus, MeterScope, MeterStatus, MeterValueGroupingWindow, UpdateMeter,
};
use serde_json::{Map, Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, created, ok, only_request, page, query};

fn meter(status: &str) -> Value {
    json!({
        "id": "mtr_test_1",
        "account_id": "acc_test_1",
        "event_name": "api.call",
        "display_name": "API calls",
        "aggregation": "sum",
        "value_key": "value",
        "customer_key": "customer_id",
        "status": status,
        "created_at": "2026-12-01T00:00:00.000Z",
        "updated_at": "2026-12-01T00:00:00.000Z",
    })
}

fn account_query() -> Vec<(String, String)> {
    vec![("account_id".to_owned(), "acc_test_1".to_owned())]
}

fn payload(customer: &str, value: i64) -> Map<String, Value> {
    Map::from_iter([("customer_id".to_owned(), json!(customer)), ("value".to_owned(), json!(value))])
}

#[tokio::test]
async fn create_sends_the_body_and_account_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters"))
        .respond_with(created(meter("active")))
        .mount(&server)
        .await;

    let params =
        CreateMeter::new("api.call", "API calls", MeterAggregation::Sum).account_id("acc_test_1").value_key("value");
    let meter = client(&server).meters().create(params).await.unwrap();
    assert_eq!(meter.id, "mtr_test_1");
    assert_eq!(meter.aggregation, MeterAggregation::Sum);
    assert_eq!(meter.status, MeterStatus::Active);

    let request = only_request(&server).await;
    assert_eq!(query(&request), account_query());
    assert_eq!(
        body(&request),
        json!({
            "event_name": "api.call",
            "display_name": "API calls",
            "aggregation": "sum",
            "value_key": "value",
        })
    );
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters"))
        .respond_with(page(vec![meter("inactive")]))
        .mount(&server)
        .await;

    let params = ListMeters::new().status(MeterStatus::Inactive).page(1u32);
    let meters = client(&server).meters().list(params).await.unwrap();
    assert_eq!(meters.data[0].status, MeterStatus::Inactive);

    let request = only_request(&server).await;
    let expected = [("page", "1"), ("status", "inactive")];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn retrieve_reads_one_meter() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters/mtr_test_1"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    let meter = client(&server).meters().retrieve("mtr_test_1").await.unwrap();
    assert_eq!(meter.event_name, "api.call");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters/mtr_test_1"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    client(&server).meters().retrieve_with("mtr_test_1", MeterScope::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(query(&only_request(&server).await), account_query());
}

#[tokio::test]
async fn update_sends_the_body_and_account_query() {
    let server = MockServer::start().await;
    let mut renamed = meter("active");
    renamed["display_name"] = json!("Requests");
    Mock::given(method("PATCH"))
        .and(path("/v1/billing/meters/mtr_test_1"))
        .respond_with(ok(renamed))
        .mount(&server)
        .await;

    let params = UpdateMeter::new().account_id("acc_test_1").display_name("Requests");
    let meter = client(&server).meters().update("mtr_test_1", params).await.unwrap();
    assert_eq!(meter.display_name, "Requests");

    let request = only_request(&server).await;
    assert_eq!(query(&request), account_query());
    assert_eq!(body(&request), json!({ "display_name": "Requests" }));
}

#[tokio::test]
async fn update_reports_an_immutable_field() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(json!({ "code": "immutable_field", "field": "aggregation" })),
        )
        .mount(&server)
        .await;

    let error = client(&server)
        .meters()
        .update("mtr_test_1", UpdateMeter::new().aggregation(MeterAggregation::Max))
        .await
        .unwrap_err();
    assert_eq!(error.error_code(), Some("immutable_field"));
    assert_eq!(error.as_api().unwrap().details.as_ref().unwrap()["field"], "aggregation");
}

#[tokio::test]
async fn deactivate_posts_to_deactivate() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/deactivate"))
        .respond_with(ok(meter("inactive")))
        .mount(&server)
        .await;

    let meter = client(&server).meters().deactivate("mtr_test_1").await.unwrap();
    assert_eq!(meter.status, MeterStatus::Inactive);
    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn deactivate_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/deactivate"))
        .respond_with(ok(meter("inactive")))
        .mount(&server)
        .await;

    client(&server).meters().deactivate_with("mtr_test_1", MeterScope::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(query(&only_request(&server).await), account_query());
}

#[tokio::test]
async fn reactivate_posts_to_reactivate() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/reactivate"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    let meter = client(&server).meters().reactivate("mtr_test_1").await.unwrap();
    assert_eq!(meter.status, MeterStatus::Active);
}

#[tokio::test]
async fn reactivate_with_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/reactivate"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    client(&server).meters().reactivate_with("mtr_test_1", MeterScope::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(query(&only_request(&server).await), account_query());
}

#[tokio::test]
async fn event_summaries_sends_the_range() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters/mtr_test_1/event-summaries"))
        .respond_with(ok(json!([
            {
                "window_start": "2026-12-01T00:00:00.000Z",
                "window_end": "2026-12-02T00:00:00.000Z",
                "value": "42.5",
            },
        ])))
        .mount(&server)
        .await;

    let params = ListMeterEventSummaries::new("cus_test_1", "2026-12-01T00:00:00Z", "2026-12-08T00:00:00Z")
        .value_grouping_window(MeterValueGroupingWindow::Day);
    let summaries = client(&server).meters().event_summaries("mtr_test_1", params).await.unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].value, "42.5");

    let request = only_request(&server).await;
    let expected = [
        ("customer_id", "cus_test_1"),
        ("end_time", "2026-12-08T00:00:00Z"),
        ("start_time", "2026-12-01T00:00:00Z"),
        ("value_grouping_window", "day"),
    ];
    assert_eq!(query(&request), expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[tokio::test]
async fn ingest_sends_one_event_as_the_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meter-events"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "message": "success",
            "success": true,
            "data": [{ "index": 0, "id": "mev_test_1", "status": "accepted" }],
        })))
        .mount(&server)
        .await;

    let event = MeterEvent::new("api.call", "2026-12-05T10:00:00Z", payload("cus_test_1", 1)).identifier("req_1");
    let results =
        client(&server).meter_events().ingest(IngestMeterEvents::new(event).account_id("acc_test_1")).await.unwrap();
    assert_eq!(results[0].status, MeterEventIngestStatus::Accepted);
    assert_eq!(results[0].id.as_deref(), Some("mev_test_1"));
    assert_eq!(results[0].error, None);

    let request = only_request(&server).await;
    assert_eq!(query(&request), account_query());
    assert_eq!(
        body(&request),
        json!({
            "event_name": "api.call",
            "timestamp": "2026-12-05T10:00:00Z",
            "payload": { "customer_id": "cus_test_1", "value": 1 },
            "identifier": "req_1",
        })
    );
}

#[tokio::test]
async fn ingest_sends_a_batch_under_events() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meter-events"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "message": "success",
            "success": true,
            "data": [
                { "index": 0, "id": "mev_test_1", "status": "duplicate" },
                {
                    "index": 1,
                    "id": null,
                    "status": "invalid",
                    "error": { "code": "invalid_event", "message": "timestamp: too old" },
                },
            ],
        })))
        .mount(&server)
        .await;

    let events = vec![
        MeterEvent::new("api.call", "2026-12-05T10:00:00Z", payload("cus_test_1", 1)),
        MeterEvent::new("api.call", "2026-01-01T00:00:00Z", payload("cus_test_1", 3)),
    ];
    let results = client(&server).meter_events().ingest(IngestMeterEvents::new(events)).await.unwrap();
    assert_eq!(results[0].status, MeterEventIngestStatus::Duplicate);
    assert_eq!(results[1].status, MeterEventIngestStatus::Invalid);
    assert_eq!(results[1].id, None);
    assert_eq!(results[1].error.as_ref().unwrap().code, "invalid_event");

    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(
        body(&request),
        json!({ "events": [
            {
                "event_name": "api.call",
                "timestamp": "2026-12-05T10:00:00Z",
                "payload": { "customer_id": "cus_test_1", "value": 1 },
            },
            {
                "event_name": "api.call",
                "timestamp": "2026-01-01T00:00:00Z",
                "payload": { "customer_id": "cus_test_1", "value": 3 },
            },
        ] })
    );
}

#[tokio::test]
async fn a_single_invalid_event_fails_the_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({ "code": "invalid_event", "message": "event_name: Required" })),
        )
        .mount(&server)
        .await;

    let event = MeterEvent::new("", "2026-12-05T10:00:00Z", Map::new());
    let error = client(&server).meter_events().ingest(IngestMeterEvents::new(event)).await.unwrap_err();
    assert_eq!(error.status(), Some(400));
    assert_eq!(error.error_code(), Some("invalid_event"));
    assert!(error.to_string().contains("event_name: Required"));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = meter("archived");
    newer["aggregation"] = json!("avg");
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).and(path("/v1/billing/meters/mtr_test_1")).respond_with(ok(newer)).mount(&server).await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "message": "success",
            "success": true,
            "data": [{ "index": 0, "id": "mev_test_1", "status": "queued", "extra": 1 }],
        })))
        .mount(&server)
        .await;

    let meter = client(&server).meters().retrieve("mtr_test_1").await.unwrap();
    assert_eq!(meter.status, MeterStatus::Unknown("archived".into()));
    assert_eq!(meter.aggregation.as_str(), "avg");

    let event = MeterEvent::new("api.call", "2026-12-05T10:00:00Z", Map::new());
    let results = client(&server).meter_events().ingest(IngestMeterEvents::new(event)).await.unwrap();
    assert_eq!(results[0].status.as_str(), "queued");
}
