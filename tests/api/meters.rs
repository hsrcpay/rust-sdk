use hsrcpay::ErrorKind;
use hsrcpay::meters::{
    CreateMeterParams, DeactivateMeterParams, IngestBody, IngestMeterEventsParams, ListMetersParams, MeterAggregation,
    MeterEventBatch, MeterEventIngestItemStatus, MeterEventSummariesParams,
    MeterEventSummariesParamsValueGroupingWindow, ReactivateMeterParams, RetrieveMeterParams, UpdateMeterParams,
};
use hsrcpay::products::CreateProductParamsStatus;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
};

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
    pairs(&[("account_id", "acc_test_1")])
}

#[tokio::test]
async fn create_sends_the_body_and_account_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters"))
        .respond_with(created(meter("active")))
        .mount(&server)
        .await;

    let params = CreateMeterParams::new("api.call", "API calls", MeterAggregation::Sum)
        .account_id("acc_test_1")
        .value_key("value");
    let meter = client(&server).meters().create(params).await.unwrap();
    assert_eq!(meter.id, "mtr_test_1");
    assert_eq!(meter.aggregation, MeterAggregation::Sum);
    assert_eq!(meter.status, CreateProductParamsStatus::Active);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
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

    let params = ListMetersParams::new().status(CreateProductParamsStatus::Inactive).account_id("acc_test_1");
    let meters = client(&server).meters().list(params).await.unwrap();
    assert_eq!(meters.data[0].status, CreateProductParamsStatus::Inactive);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1"), ("status", "inactive")]));
}

#[tokio::test]
async fn retrieve_reads_one_meter() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters/mtr_test_1"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    let meter = client(&server).meters().retrieve("mtr_test_1", RetrieveMeterParams::new()).await.unwrap();
    assert_eq!(meter.event_name, "api.call");
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/billing/meters/mtr_test_1"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    let params = RetrieveMeterParams::new().account_id("acc_test_1");
    client(&server).meters().retrieve("mtr_test_1", params).await.unwrap();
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

    let params = UpdateMeterParams::new().account_id("acc_test_1").display_name("Requests");
    let meter = client(&server).meters().update("mtr_test_1", params).await.unwrap();
    assert_eq!(meter.display_name, "Requests");

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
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
        .update("mtr_test_1", UpdateMeterParams::new().aggregation(MeterAggregation::Max))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.error_code(), Some("immutable_field"));
    assert_eq!(error.as_api().unwrap().param.as_deref(), Some("aggregation"));
}

#[tokio::test]
async fn deactivate_posts_without_a_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/deactivate"))
        .respond_with(ok(meter("inactive")))
        .mount(&server)
        .await;

    let meter = client(&server).meters().deactivate("mtr_test_1", DeactivateMeterParams::new()).await.unwrap();
    assert_eq!(meter.status, CreateProductParamsStatus::Inactive);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(query(&request).is_empty());
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn deactivate_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/deactivate"))
        .respond_with(ok(meter("inactive")))
        .mount(&server)
        .await;

    let params = DeactivateMeterParams::new().account_id("acc_test_1");
    client(&server).meters().deactivate("mtr_test_1", params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), account_query());
}

#[tokio::test]
async fn reactivate_posts_to_reactivate_with_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/billing/meters/mtr_test_1/reactivate"))
        .respond_with(ok(meter("active")))
        .mount(&server)
        .await;

    let params = ReactivateMeterParams::new().account_id("acc_test_1");
    let meter = client(&server).meters().reactivate("mtr_test_1", params).await.unwrap();
    assert_eq!(meter.status, CreateProductParamsStatus::Active);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), account_query());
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

    let event = json!({ "event_name": "api.call", "identifier": null, "payload": { "value": 3 } });
    let single: std::collections::BTreeMap<String, Value> = serde_json::from_value(event.clone()).unwrap();
    let results =
        client(&server).meter_events().ingest(IngestBody::Map(single), IngestMeterEventsParams::new()).await.unwrap();
    assert_eq!(results[0].status, MeterEventIngestItemStatus::Accepted);

    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(body(&request), event);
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

    let params = MeterEventSummariesParams::new("cus_test_1", "2026-12-01T00:00:00Z", "2026-12-08T00:00:00Z")
        .value_grouping_window(MeterEventSummariesParamsValueGroupingWindow::Day);
    let summaries = client(&server).meters().event_summaries("mtr_test_1", params).await.unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].value, "42.5");

    let request = only_request(&server).await;
    let expected = pairs(&[
        ("customer_id", "cus_test_1"),
        ("end_time", "2026-12-08T00:00:00Z"),
        ("start_time", "2026-12-01T00:00:00Z"),
        ("value_grouping_window", "day"),
    ]);
    assert_eq!(query(&request), expected);
}

#[tokio::test]
async fn ingest_posts_with_the_account_and_reads_every_result() {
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
        json!({ "event_name": "api.call", "identifier": "evt_1", "payload": { "value": 1 } }),
        json!({ "event_name": "api.call", "identifier": "evt_2", "payload": { "value": 2 } }),
    ];
    let batch = IngestBody::MeterEventBatch(MeterEventBatch::new(events.clone()));
    let params = IngestMeterEventsParams::new().account_id("acc_test_1");
    let results = client(&server).meter_events().ingest(batch, params).await.unwrap();
    assert_eq!(results[0].status, MeterEventIngestItemStatus::Duplicate);
    assert_eq!(results[1].status, MeterEventIngestItemStatus::Invalid);
    assert_eq!(results[1].id, None);
    assert_eq!(results[1].error.as_ref().unwrap().code, "invalid_event");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), account_query());
    assert_eq!(body(&request), json!({ "events": events }));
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

    let meter = client(&server).meters().retrieve("mtr_test_1", RetrieveMeterParams::new()).await.unwrap();
    assert_eq!(meter.status, CreateProductParamsStatus::Unknown("archived".into()));
    assert_eq!(meter.aggregation.as_str(), "avg");

    let batch = IngestBody::MeterEventBatch(MeterEventBatch::new(vec![json!({ "event_name": "api.call" })]));
    let results = client(&server).meter_events().ingest(batch, IngestMeterEventsParams::new()).await.unwrap();
    assert_eq!(results[0].status.as_str(), "queued");
}
