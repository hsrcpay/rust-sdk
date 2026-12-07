use hsrcpay::Currency;
use hsrcpay::reports::{ExportReport, GetPaymentsSummary, ReportType};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{body, client, ok, only_request, query};

fn summary() -> Value {
    json!({
        "start": "2026-06-01",
        "end": "2026-06-02",
        "currencies": [{
            "currency": "TRY",
            "gross_volume": 250000,
            "payment_count": 3,
            "refunded_amount": 5000,
            "refund_count": 1,
            "disputed_amount": 0,
            "dispute_count": 0,
            "dispute_lost_amount": 0,
            "net_volume": 245000,
            "series": [
                { "date": "2026-06-01", "gross_volume": 250000, "refunded_amount": 5000, "net_volume": 245000, "payment_count": 3 },
                { "date": "2026-06-02", "gross_volume": 0, "refunded_amount": 0, "net_volume": 0, "payment_count": 0 },
            ],
        }],
    })
}

fn export() -> Value {
    json!({
        "type": "refunds",
        "filename": "refunds-2026-06-01-2026-06-02.csv",
        "content_type": "text/csv",
        "content": "id,amount\nre_1,5000\n",
        "row_count": 1,
    })
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

#[tokio::test]
async fn payments_summary_sends_the_range() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/reports/payments-summary"))
        .respond_with(ok(summary()))
        .mount(&server)
        .await;

    let params = GetPaymentsSummary::new().from("2026-06-01").to("2026-06-02").currency(Currency::Try);
    let summary = client(&server).reports().payments_summary(params).await.unwrap();
    let try_summary = &summary.currencies[0];
    assert_eq!(try_summary.currency, Currency::Try);
    assert_eq!(try_summary.net_volume, 245000);
    assert_eq!(try_summary.series.len(), 2);
    assert_eq!(try_summary.series[1].payment_count, 0);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("currency", "TRY"), ("from", "2026-06-01"), ("to", "2026-06-02")]));
}

#[tokio::test]
async fn export_sends_the_body_and_the_account_in_the_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/reports/export")).respond_with(ok(export())).mount(&server).await;

    let params = ExportReport::new(ReportType::Refunds).account_id("ac_test_1").from("2026-06-01");
    let report = client(&server).reports().export(params).await.unwrap();
    assert_eq!(report.r#type, ReportType::Refunds);
    assert_eq!(report.row_count, 1);
    assert!(report.content.starts_with("id,amount"));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("account_id", "ac_test_1")]));
    assert_eq!(body(&request), json!({ "type": "refunds", "from": "2026-06-01" }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = export();
    newer["type"] = json!("payouts");
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("POST")).respond_with(ok(newer)).mount(&server).await;

    let report = client(&server).reports().export(ExportReport::new(ReportType::Payments)).await.unwrap();
    assert_eq!(report.r#type, ReportType::Unknown("payouts".into()));
}
