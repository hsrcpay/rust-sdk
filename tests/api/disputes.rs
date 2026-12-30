use hsrcpay::disputes::{
    AcceptDisputeParams, CloseTestDisputeParams, CloseTestDisputeParamsOutcome, CreateTestDisputeParams,
    DisputeEvidenceFileContentType, DisputeEvidenceFilePurpose, DisputeReason, DisputeStatus, ListDisputesParams,
    RetrieveDisputeParams, UpdateDisputeParams, UpdateDisputeParamsEvidence,
};
use hsrcpay::payments::ListPaymentsParamsStatus;
use hsrcpay::{Currency, ErrorKind};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, failure, idempotency_key, ok, only_request, page, pairs,
    query,
};

fn dispute() -> Value {
    json!({
        "id": "dp_test_1",
        "account_id": "acc_test_1",
        "payment_id": "pmt_test_1",
        "charge_id": "ch_test_1",
        "amount": 2500,
        "currency": "TRY",
        "reason": "fraudulent",
        "status": "needs_response",
        "evidence": { "product_description": "Annual plan" },
        "evidence_due_by": "2026-06-20T09:09:18.120Z",
        "provider_reference": null,
        "payment_provider_config_id": "ppc_test_1",
        "provider_identifier": "stripe",
        "metadata": { "case": "c-1" },
        "submitted_at": null,
        "closed_at": null,
        "funds_withdrawn_at": null,
        "funds_reinstated_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "response_channel": "platform",
        "answer_unconfirmed": false,
    })
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/disputes")).respond_with(page(vec![dispute()])).mount(&server).await;

    let params = ListDisputesParams::new()
        .account_id("acc_test_1")
        .status(ListPaymentsParamsStatus::String("needs_response".into()))
        .payment_id("pmt_test_1")
        .include_payment(true);
    let disputes = client(&server).disputes().list(params).await.unwrap();
    assert_eq!(disputes.data[0].id, "dp_test_1");

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("account_id", "acc_test_1"),
            ("include_payment", "true"),
            ("payment_id", "pmt_test_1"),
            ("status", "needs_response"),
        ])
    );
}

#[tokio::test]
async fn retrieve_reads_one_dispute() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/disputes/dp_test_1")).respond_with(ok(dispute())).mount(&server).await;

    let dispute = client(&server).disputes().retrieve("dp_test_1", RetrieveDisputeParams::new()).await.unwrap();
    assert_eq!(dispute.amount, 2500);
    assert_eq!(dispute.currency, Currency::Try);
    assert_eq!(dispute.reason, DisputeReason::Fraudulent);
    assert_eq!(dispute.status, DisputeStatus::NeedsResponse);
    assert_eq!(dispute.evidence.product_description.as_deref(), Some("Annual plan"));
    assert_eq!(dispute.evidence.customer_email, None);
    assert_eq!(dispute.metadata["case"], "c-1");
    assert_eq!(dispute.evidence_files, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_sends_the_account_and_reads_the_evidence_files() {
    let server = MockServer::start().await;
    let mut body = dispute();
    body["evidence_files"] = json!([{
        "object": "dispute_evidence_file", "id": "def_1", "dispute_id": "dp_test_1", "purpose": "receipt",
        "name": "receipt.pdf", "content_type": "application/pdf", "size_bytes": 2048,
        "created_at": "2026-06-13T09:09:18.120Z",
    }]);
    Mock::given(method("GET")).and(path("/v1/disputes/dp_test_1")).respond_with(ok(body)).mount(&server).await;

    let dispute = client(&server)
        .disputes()
        .retrieve("dp_test_1", RetrieveDisputeParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    let file = &dispute.evidence_files.unwrap()[0];
    assert_eq!(file.purpose, DisputeEvidenceFilePurpose::Receipt);
    assert_eq!(file.content_type, DisputeEvidenceFileContentType::ApplicationPdf);
    assert_eq!(file.size_bytes, 2048);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn update_sends_the_evidence() {
    let server = MockServer::start().await;
    let mut submitted = dispute();
    submitted["status"] = json!("under_review");
    submitted["submitted_at"] = json!("2026-06-14T09:00:00.000Z");
    Mock::given(method("PATCH")).and(path("/v1/disputes/dp_test_1")).respond_with(ok(submitted)).mount(&server).await;

    let mut metadata = hsrcpay::Metadata::new();
    metadata.insert("case".into(), json!("c-1"));
    let params = UpdateDisputeParams::new()
        .account_id("acc_test_1")
        .evidence(
            UpdateDisputeParamsEvidence::new().product_description("Annual plan").customer_email("ada@example.com"),
        )
        .metadata(metadata)
        .submit(true);
    let dispute = client(&server).disputes().update("dp_test_1", params).await.unwrap();
    assert_eq!(dispute.status, DisputeStatus::UnderReview);

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "evidence": { "product_description": "Annual plan", "customer_email": "ada@example.com" },
            "metadata": { "case": "c-1" },
            "submit": true,
        })
    );
}

#[tokio::test]
async fn update_exposes_the_refusal_code() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .respond_with(failure(409, "invalid_request_error", "dispute_evidence_window_closed", "Evidence window closed"))
        .mount(&server)
        .await;

    let error =
        client(&server).disputes().update("dp_test_1", UpdateDisputeParams::new().submit(true)).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(error.error_code(), Some("dispute_evidence_window_closed"));
}

#[tokio::test]
async fn accept_posts_without_a_body() {
    let server = MockServer::start().await;
    let mut lost = dispute();
    lost["status"] = json!("lost");
    lost["closed_at"] = json!("2026-06-14T09:00:00.000Z");
    Mock::given(method("POST")).and(path("/v1/disputes/dp_test_1/accept")).respond_with(ok(lost)).mount(&server).await;

    let dispute = client(&server).disputes().accept("dp_test_1", AcceptDisputeParams::new()).await.unwrap();
    assert_eq!(dispute.status, DisputeStatus::Lost);
    assert!(dispute.closed_at.is_some());

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(query(&request).is_empty());
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn accept_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/disputes/dp_test_1/accept"))
        .respond_with(ok(dispute()))
        .mount(&server)
        .await;

    client(&server).disputes().accept("dp_test_1", AcceptDisputeParams::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn create_test_sends_the_payment() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/disputes")).respond_with(created(dispute())).mount(&server).await;

    let params = CreateTestDisputeParams::new("pmt_test_1")
        .account_id("acc_test_1")
        .reason(DisputeReason::Fraudulent)
        .amount(2500);
    let dispute = client(&server).disputes().create_test(params).await.unwrap();
    assert_eq!(dispute.payment_id, "pmt_test_1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({ "payment_id": "pmt_test_1", "reason": "fraudulent", "amount": 2500 }));
}

#[tokio::test]
async fn close_test_sends_the_outcome() {
    let server = MockServer::start().await;
    let mut won = dispute();
    won["status"] = json!("won");
    Mock::given(method("POST")).and(path("/v1/disputes/dp_test_1/close")).respond_with(ok(won)).mount(&server).await;

    let dispute = client(&server)
        .disputes()
        .close_test("dp_test_1", CloseTestDisputeParams::new(CloseTestDisputeParamsOutcome::Won))
        .await
        .unwrap();
    assert_eq!(dispute.status, DisputeStatus::Won);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(query(&request).is_empty());
    assert_eq!(body(&request), json!({ "outcome": "won" }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = dispute();
    newer["status"] = json!("warning_needs_response");
    newer["reason"] = json!("bank_cannot_process");
    newer["evidence"]["receipt"] = json!("r-1");
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let dispute = client(&server).disputes().retrieve("dp_test_1", RetrieveDisputeParams::new()).await.unwrap();
    assert_eq!(dispute.status, DisputeStatus::Unknown("warning_needs_response".into()));
    assert_eq!(dispute.reason, DisputeReason::Unknown("bank_cannot_process".into()));
}
