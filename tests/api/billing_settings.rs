use hsrcpay::billing_settings::{
    BillingSettingsDunningEndAction, BillingSettingsTrialEndWithoutPaymentMethod, RetrieveBillingSettingsParams,
    UpdateBillingSettingsParams, UpdateBillingSettingsParamsCollection, UpdateBillingSettingsParamsCustomerEmails,
    UpdateBillingSettingsParamsDunning, UpdateBillingSettingsParamsInvoice,
};
use hsrcpay::customers::PendingInvoiceItemInvoiceResultCollectionBehavior;
use hsrcpay::subscriptions::SubscriptionChangeProrationBehavior;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::common::{body, client, idempotency_key, ok, only_request, pairs, query, requests};

fn settings() -> Value {
    json!({
        "collection": { "default_behavior": "auto_charge", "days_until_due": 7 },
        "dunning": {
            "retry_schedule_days": [3, 5, 7],
            "end_action": "cancel",
            "retry_hard_declines": false,
            "continue_renewals_while_past_due": false,
        },
        "trial": { "end_without_payment_method": "create_invoice", "reminder_days_before": 3 },
        "renewal": { "reminder_days_before": 7 },
        "proration": { "default_behavior": "create_prorations" },
        "invoice": { "number_prefix": "INV" },
        "customer_emails": {
            "enabled": true,
            "invoice_sent": true,
            "payment_failed": true,
            "receipt": true,
            "trial_ending": true,
            "upcoming_renewal": true,
            "subscription_canceled": false,
        },
    })
}

#[tokio::test]
async fn retrieve_reads_the_settings() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/billing/settings")).respond_with(ok(settings())).mount(&server).await;

    let settings = client(&server).billing_settings().retrieve(RetrieveBillingSettingsParams::new()).await.unwrap();
    assert_eq!(settings.collection.default_behavior, PendingInvoiceItemInvoiceResultCollectionBehavior::AutoCharge);
    assert_eq!(settings.dunning.retry_schedule_days, [3, 5, 7]);
    assert_eq!(settings.dunning.end_action, BillingSettingsDunningEndAction::Cancel);
    assert_eq!(settings.trial.end_without_payment_method, BillingSettingsTrialEndWithoutPaymentMethod::CreateInvoice);
    assert_eq!(settings.proration.default_behavior, SubscriptionChangeProrationBehavior::CreateProrations);
    assert!(!settings.customer_emails.subscription_canceled);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_sends_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/billing/settings")).respond_with(ok(settings())).mount(&server).await;

    let settings = client(&server)
        .billing_settings()
        .retrieve(RetrieveBillingSettingsParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert_eq!(settings.invoice.number_prefix, "INV");
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn update_sends_only_the_given_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).and(path("/v1/billing/settings")).respond_with(ok(settings())).mount(&server).await;

    let params = UpdateBillingSettingsParams::new()
        .account_id("acc_test_1")
        .collection(UpdateBillingSettingsParamsCollection::new().days_until_due(14))
        .dunning(
            UpdateBillingSettingsParamsDunning::new()
                .retry_schedule_days(vec![1, 3, 5, 7])
                .end_action(BillingSettingsDunningEndAction::MarkUnpaid),
        )
        .invoice(UpdateBillingSettingsParamsInvoice::new().number_prefix("ACME"))
        .customer_emails(UpdateBillingSettingsParamsCustomerEmails::new().receipt(false));
    let settings = client(&server).billing_settings().update(params).await.unwrap();
    assert_eq!(settings.renewal.reminder_days_before, 7);

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "collection": { "days_until_due": 14 },
            "dunning": { "retry_schedule_days": [1, 3, 5, 7], "end_action": "mark_unpaid" },
            "invoice": { "number_prefix": "ACME" },
            "customer_emails": { "receipt": false },
        })
    );
}

#[tokio::test]
async fn update_is_sent_once() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH")).respond_with(ResponseTemplate::new(503)).mount(&server).await;

    let error = client(&server).billing_settings().update(UpdateBillingSettingsParams::new()).await.unwrap_err();
    assert_eq!(error.status(), Some(503));
    assert_eq!(requests(&server).await.len(), 1);
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = settings();
    newer["dunning"]["end_action"] = json!("pause");
    newer["trial"]["end_without_payment_method"] = json!("extend");
    newer["proration"]["default_behavior"] = json!("daily");
    newer["a_new_section"] = json!({ "nested": true });
    newer["invoice"]["footer"] = json!("Thanks");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let settings = client(&server).billing_settings().retrieve(RetrieveBillingSettingsParams::new()).await.unwrap();
    assert_eq!(settings.dunning.end_action, BillingSettingsDunningEndAction::Unknown("pause".into()));
    assert_eq!(settings.trial.end_without_payment_method.as_str(), "extend");
    assert_eq!(settings.proration.default_behavior.as_str(), "daily");
}
