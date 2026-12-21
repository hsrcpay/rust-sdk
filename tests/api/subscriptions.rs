use hsrcpay::Currency;
use hsrcpay::customers::PendingInvoiceItemInvoiceResultCollectionBehavior as CollectionBehavior;
use hsrcpay::payments::ListPaymentsParamsStatus;
use hsrcpay::subscriptions::{
    CancelSubscriptionChangeParams, CancelSubscriptionParams, CancelSubscriptionParamsCancel, CreateSubscriptionParams,
    CreateSubscriptionParamsItem, ExtendTrialSubscriptionParams, ListSubscriptionsParams,
    PreviewSubscriptionChangeParams, RetryPaymentSubscriptionParams, ScheduleSubscriptionChangeParams,
    ScheduleSubscriptionChangeParamsTiming, SendReminderSubscriptionParams, StatsSubscriptionParams,
    SubscriptionChangeChangeType, SubscriptionChangePaymentBehavior, SubscriptionChangeProrationBehavior,
    SubscriptionChangeStatus, SubscriptionDunningStateLastDeclineType, SubscriptionDunningStateStatus,
    SubscriptionItemStatus, SubscriptionStatus, UpdateSubscriptionParams, UpdateSubscriptionParamsSubscription,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

use crate::common::{
    assert_generated_idempotency_key, body, client, created, idempotency_key, ok, only_request, page, pairs, query,
};

fn subscription() -> Value {
    json!({
        "id": "sub_test_1",
        "account_id": "acc_test_1",
        "customer_id": "cus_test_1",
        "payment_method_id": "pm_test_1",
        "wallet_id": null,
        "currency": "TRY",
        "status": "past_due",
        "start_date": "2026-11-01T00:00:00.000Z",
        "end_date": null,
        "trial_start_at": null,
        "trial_end_at": null,
        "billing_cycle_anchor": null,
        "collection_behavior": "auto_charge",
        "days_until_due": null,
        "trial_will_end_notified_at": null,
        "renewal_reminder_sent_for": null,
        "cancel_at_period_end": false,
        "canceled_at": null,
        "canceled_reason": null,
        "metadata": { "plan": "pro" },
        "created_at": "2026-11-01T00:00:00.000Z",
        "updated_at": "2026-12-01T00:00:00.000Z",
        "items": [{
            "id": "subi_test_1",
            "subscription_id": "sub_test_1",
            "price_id": "price_test_1",
            "status": "active",
            "quantity": 2,
            "period_start": "2026-12-01T00:00:00.000Z",
            "period_end": "2027-01-01T00:00:00.000Z",
            "replaced_by_item_id": null,
            "replaced_at": null,
            "canceled_at": null,
            "canceled_reason": null,
            "metadata": {},
            "created_at": "2026-11-01T00:00:00.000Z",
            "updated_at": "2026-12-01T00:00:00.000Z",
        }],
        "dunning_state": {
            "id": "dun_test_1",
            "subscription_id": "sub_test_1",
            "status": "active",
            "attempt_count": 1,
            "max_attempts": 4,
            "next_retry_at": "2026-12-04T00:00:00.000Z",
            "last_attempt_at": "2026-12-01T00:00:00.000Z",
            "last_failure_code": "insufficient_funds",
            "last_decline_type": "soft",
            "invoice_id": "in_test_1",
            "last_payment_id": "pmt_test_1",
            "created_at": "2026-12-01T00:00:00.000Z",
            "updated_at": "2026-12-01T00:00:00.000Z",
        },
    })
}

fn change() -> Value {
    json!({
        "id": "subch_test_1",
        "subscription_id": "sub_test_1",
        "change_type": "replace_item",
        "old_item_id": "subi_test_1",
        "old_price_id": "price_test_1",
        "new_price_id": "price_test_2",
        "old_quantity": 2,
        "new_quantity": 2,
        "effective_at": "2027-01-01T00:00:00.000Z",
        "expires_at": null,
        "proration_behavior": "none",
        "proration_amount": 0,
        "payment_behavior": "pending_if_incomplete",
        "currency": "TRY",
        "invoice_id": null,
        "status": "pending_payment",
        "canceled_at": null,
        "canceled_reason": null,
        "superseded_by_id": null,
        "created_at": "2026-12-05T00:00:00.000Z",
        "updated_at": "2026-12-05T00:00:00.000Z",
    })
}

#[tokio::test]
async fn create_sends_the_body_and_account_query() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions"))
        .respond_with(created(subscription()))
        .mount(&server)
        .await;

    let params = CreateSubscriptionParams::new(
        "cus_test_1",
        Currency::Try,
        vec![CreateSubscriptionParamsItem::new("price_test_1").quantity(2)],
    )
    .account_id("acc_test_1")
    .payment_method_id(Some("pm_test_1".into()))
    .trial_period_days(Some(14))
    .collection_behavior(Some(CollectionBehavior::Email))
    .days_until_due(Some(7));
    let subscription = client(&server).subscriptions().create(params).await.unwrap();
    assert_eq!(subscription.id, "sub_test_1");
    assert_eq!(subscription.status, SubscriptionStatus::PastDue);
    assert_eq!(subscription.items[0].status, SubscriptionItemStatus::Active);
    assert_eq!(subscription.items[0].quantity, 2.0);
    let dunning = subscription.dunning_state.unwrap();
    assert_eq!(dunning.status, SubscriptionDunningStateStatus::Active);
    assert_eq!(dunning.last_decline_type, Some(SubscriptionDunningStateLastDeclineType::Soft));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "customer_id": "cus_test_1",
            "currency": "TRY",
            "items": [{ "price_id": "price_test_1", "quantity": 2 }],
            "payment_method_id": "pm_test_1",
            "trial_period_days": 14,
            "collection_behavior": "email",
            "days_until_due": 7,
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_subscription() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions/sub_test_1"))
        .respond_with(ok(subscription()))
        .mount(&server)
        .await;

    let subscription = client(&server).subscriptions().retrieve("sub_test_1").await.unwrap();
    assert_eq!(subscription.currency, Currency::Try);
    assert_eq!(subscription.collection_behavior, Some(CollectionBehavior::AutoCharge));
    assert_eq!(subscription.metadata["plan"], "pro");
    assert_eq!(subscription.end_date, None);
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions"))
        .respond_with(page(vec![subscription()]))
        .mount(&server)
        .await;

    let params = ListSubscriptionsParams::new()
        .customer_id("cus_test_1")
        .status(ListPaymentsParamsStatus::String("active".into()));
    let subscriptions = client(&server).subscriptions().list(params).await.unwrap();
    assert_eq!(subscriptions.data.len(), 1);

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("customer_id", "cus_test_1"), ("status", "active")]));
}

#[tokio::test]
async fn update_wraps_the_fields_in_subscription() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/subscriptions/sub_test_1"))
        .respond_with(ok(subscription()))
        .mount(&server)
        .await;

    let fields = UpdateSubscriptionParamsSubscription::new()
        .payment_method_id(Some("pm_test_2".to_owned()))
        .collection_behavior(None)
        .days_until_due(Some(10));
    let subscription =
        client(&server).subscriptions().update("sub_test_1", UpdateSubscriptionParams::new(fields)).await.unwrap();
    assert_eq!(subscription.id, "sub_test_1");

    let request = only_request(&server).await;
    assert_eq!(idempotency_key(&request), None);
    assert_eq!(
        body(&request),
        json!({ "subscription": {
            "payment_method_id": "pm_test_2",
            "collection_behavior": null,
            "days_until_due": 10,
        } })
    );
}

#[tokio::test]
async fn cancel_wraps_the_fields_in_cancel() {
    let server = MockServer::start().await;
    let mut canceled = subscription();
    canceled["status"] = json!("canceled");
    canceled["canceled_at"] = json!("2026-12-05T00:00:00.000Z");
    canceled["canceled_reason"] = json!("too expensive");
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/cancel"))
        .respond_with(ok(canceled))
        .mount(&server)
        .await;

    let fields = CancelSubscriptionParamsCancel::new().canceled_reason(Some("too expensive".into())).prorate(true);
    let subscription =
        client(&server).subscriptions().cancel("sub_test_1", CancelSubscriptionParams::new(fields)).await.unwrap();
    assert_eq!(subscription.status, SubscriptionStatus::Canceled);
    assert_eq!(subscription.canceled_reason.as_deref(), Some("too expensive"));

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "cancel": { "canceled_reason": "too expensive", "prorate": true } }));
}

#[tokio::test]
async fn resume_posts_without_a_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/resume"))
        .respond_with(ok(subscription()))
        .mount(&server)
        .await;

    let subscription = client(&server).subscriptions().resume("sub_test_1").await.unwrap();
    assert!(!subscription.cancel_at_period_end);
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn extend_trial_sends_the_new_end() {
    let server = MockServer::start().await;
    let mut trialing = subscription();
    trialing["status"] = json!("trialing");
    trialing["trial_end_at"] = json!("2027-01-15T00:00:00.000Z");
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/extend-trial"))
        .respond_with(ok(trialing))
        .mount(&server)
        .await;

    let params = ExtendTrialSubscriptionParams::new("2027-01-15T00:00:00Z").account_id("acc_test_1");
    let subscription = client(&server).subscriptions().extend_trial("sub_test_1", params).await.unwrap();
    assert_eq!(subscription.status, SubscriptionStatus::Trialing);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({ "trial_end_at": "2027-01-15T00:00:00Z" }));
}

#[tokio::test]
async fn retry_payment_reads_the_outcome() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/retry-payment"))
        .respond_with(ok(json!({
            "subscription": subscription(),
            "invoice_id": "in_test_1",
            "charged": false,
            "payment_id": "pmt_test_2",
            "failure_code": "insufficient_funds",
        })))
        .mount(&server)
        .await;

    let result = client(&server)
        .subscriptions()
        .retry_payment("sub_test_1", RetryPaymentSubscriptionParams::new().account_id("acc_test_1"))
        .await
        .unwrap();
    assert!(!result.charged);
    assert_eq!(result.failure_code.as_deref(), Some("insufficient_funds"));
    assert_eq!(result.subscription.id, "sub_test_1");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn send_reminder_reads_the_result() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/send-reminder"))
        .respond_with(ok(json!({ "subscription_id": "sub_test_1", "invoice_id": "in_test_1", "sent": true })))
        .mount(&server)
        .await;

    let result = client(&server)
        .subscriptions()
        .send_reminder("sub_test_1", SendReminderSubscriptionParams::new())
        .await
        .unwrap();
    assert_eq!(result.invoice_id, "in_test_1");
    assert_eq!(result.sent, json!(true));
    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert!(query(&request).is_empty());
}

#[tokio::test]
async fn stats_reads_the_counts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions/stats"))
        .respond_with(ok(json!({
            "counts": [{ "status": "active", "count": 7 }, { "status": "past_due", "count": 1 }],
            "total": 8,
            "renewing_count": 6,
        })))
        .mount(&server)
        .await;

    let stats =
        client(&server).subscriptions().stats(StatsSubscriptionParams::new().account_id("acc_test_1")).await.unwrap();
    assert_eq!(stats.total, 8);
    assert_eq!(stats.counts[1].status, SubscriptionStatus::PastDue);
    assert_eq!(query(&only_request(&server).await), pairs(&[("account_id", "acc_test_1")]));
}

#[tokio::test]
async fn changes_list_reads_a_plain_array() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions/sub_test_1/changes"))
        .respond_with(ok(json!([change()])))
        .mount(&server)
        .await;

    let changes = client(&server).subscriptions().changes().list("sub_test_1").await.unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].change_type, SubscriptionChangeChangeType::ReplaceItem);
    assert_eq!(changes[0].status, SubscriptionChangeStatus::PendingPayment);
    assert_eq!(changes[0].old_quantity, Some(2.0));
}

#[tokio::test]
async fn changes_preview_sends_the_change() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/changes/preview"))
        .respond_with(ok(json!({
            "subscription_id": "sub_test_1",
            "change_type": "quantity_change",
            "effective_at": "2026-12-05T00:00:00.000Z",
            "proration_behavior": "create_prorations",
            "currency": "TRY",
            "amount_due_now": 1500,
            "credit_amount": 0,
        })))
        .mount(&server)
        .await;

    let params = PreviewSubscriptionChangeParams::new(SubscriptionChangeChangeType::QuantityChange)
        .item_id("subi_test_1")
        .quantity(3)
        .proration_behavior(SubscriptionChangeProrationBehavior::CreateProrations);
    let preview = client(&server).subscriptions().changes().preview("sub_test_1", params).await.unwrap();
    assert_eq!(preview.amount_due_now, 1500);
    assert_eq!(preview.proration_behavior, SubscriptionChangeProrationBehavior::CreateProrations);

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({
            "change_type": "quantity_change",
            "item_id": "subi_test_1",
            "quantity": 3,
            "proration_behavior": "create_prorations",
        })
    );
}

#[tokio::test]
async fn changes_schedule_sends_the_change() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/changes"))
        .respond_with(created(change()))
        .mount(&server)
        .await;

    let params = ScheduleSubscriptionChangeParams::new(SubscriptionChangeChangeType::ReplaceItem)
        .item_id("subi_test_1")
        .price_id("price_test_2")
        .timing(ScheduleSubscriptionChangeParamsTiming::PeriodEnd)
        .payment_behavior(SubscriptionChangePaymentBehavior::AllowIncomplete);
    let change = client(&server).subscriptions().changes().schedule("sub_test_1", params).await.unwrap();
    assert_eq!(change.id, "subch_test_1");
    assert_eq!(change.payment_behavior, SubscriptionChangePaymentBehavior::PendingIfIncomplete);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({
            "change_type": "replace_item",
            "item_id": "subi_test_1",
            "price_id": "price_test_2",
            "timing": "period_end",
            "payment_behavior": "allow_incomplete",
        })
    );
}

#[tokio::test]
async fn changes_cancel_sends_the_reason() {
    let server = MockServer::start().await;
    let mut canceled = change();
    canceled["status"] = json!("canceled");
    canceled["canceled_reason"] = json!("customer changed mind");
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_test_1/changes/subch_test_1/cancel"))
        .respond_with(ok(canceled))
        .mount(&server)
        .await;

    let params = CancelSubscriptionChangeParams::new().canceled_reason(Some("customer changed mind".into()));
    let change = client(&server).subscriptions().changes().cancel("sub_test_1", "subch_test_1", params).await.unwrap();
    assert_eq!(change.status, SubscriptionChangeStatus::Canceled);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(body(&request), json!({ "canceled_reason": "customer changed mind" }));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = subscription();
    newer["status"] = json!("paused");
    newer["collection_behavior"] = json!("invoice_portal");
    newer["a_new_field"] = json!({ "nested": true });
    newer["items"][0]["status"] = json!("frozen");
    newer["items"][0]["new"] = json!(1);
    newer["dunning_state"]["last_decline_type"] = json!("fraud");
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let subscription = client(&server).subscriptions().retrieve("sub_test_1").await.unwrap();
    assert_eq!(subscription.status, SubscriptionStatus::Unknown("paused".into()));
    assert_eq!(subscription.collection_behavior.unwrap().as_str(), "invoice_portal");
    assert_eq!(subscription.items[0].status, SubscriptionItemStatus::Unknown("frozen".into()));
    assert_eq!(
        subscription.dunning_state.unwrap().last_decline_type,
        Some(SubscriptionDunningStateLastDeclineType::Unknown("fraud".into()))
    );
}
