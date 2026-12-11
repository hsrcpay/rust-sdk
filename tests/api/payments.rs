use hsrcpay::charges::{CustomerAction, DeclineClass};
use hsrcpay::payments::{
    CaptureMethod, Card, CardAuthentication, CardPreferences, Channel, ConfirmPayment, CreateCardPreferences,
    CreatePayment, CreatePaymentPreferences, CryptoInput, ListPayments, ListTimeline, MethodKind, NextAction,
    PayerIdentity, PaymentMethodInput, PaymentPreferences, PaymentStatus, RefundDestinationInput, RefundPayment,
    RetrievePayment, TimelineActor, TimelineSeverity, WalletBrand, WalletInput,
};
use hsrcpay::refunds::RefundReason;
use hsrcpay::routing_plans::RoutingOrigin;
use hsrcpay::{Currency, ErrorKind, Metadata};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::charges::{attempt, charge};
use crate::common::{body, client, created, failure, ok, only_request, page, public_client, query};
use crate::routing_plans::routing_plan;

fn payment() -> Value {
    json!({
        "object": "payment",
        "id": "pmt_test_1",
        "account_id": "acc_test_1",
        "customer_id": null,
        "product_id": null,
        "price_id": "price_test_1",
        "amount": 2500,
        "currency": "TRY",
        "status": "REQUIRES_ACTION",
        "metadata": { "cart_id": "CART-1042" },
        "created_at": "2026-06-13T09:09:18.120Z",
        "updated_at": "2026-06-13T09:10:40.232Z",
        "checkout_session_id": null,
        "installments": null,
        "preferences": { "capture": "manual", "card": { "authentication": "automatic" }, "configIds": ["ppc_test_1"] },
        "next_action": { "type": "three_ds_form", "url": "https://api.hsrcpay.com/l/abc" },
        "routing_origin": "PINNED",
    })
}

fn expanded_payment() -> Value {
    let mut payment = payment();
    payment["charges"] = json!([charge()]);
    payment["latest_attempt"] = attempt();
    payment["routing_plans"] = json!([routing_plan()]);
    payment["customer"] = json!({ "object": "customer", "id": "cus_test_1" });
    payment["events"] = json!([{ "type": "payment.created" }]);
    payment
}

fn pairs<const N: usize>(expected: [(&str, &str); N]) -> Vec<(String, String)> {
    expected.map(|(key, value)| (key.to_owned(), value.to_owned())).to_vec()
}

#[tokio::test]
async fn create_sends_the_body_and_the_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payments")).respond_with(created(payment())).mount(&server).await;

    let mut metadata = Metadata::new();
    metadata.insert("cart_id".into(), json!("CART-1042"));
    let params = CreatePayment::new()
        .account_id("acc_test_1")
        .amount(2500)
        .currency(Currency::Try)
        .price_id("price_test_1")
        .installments(3u32)
        .metadata(metadata)
        .preferences(
            PaymentPreferences::new()
                .capture(CaptureMethod::Automatic)
                .card(CardPreferences::new(CardAuthentication::Required))
                .method_kinds([MethodKind::Card, MethodKind::Wallet])
                .channel(Channel::MobileApp)
                .config_ids(["ppc_test_1".to_owned()]),
        );
    let payment = client(&server).payments().create(params).await.unwrap();
    assert_eq!(payment.status, PaymentStatus::RequiresAction);
    assert_eq!(payment.preferences.capture, Some(CaptureMethod::Manual));
    assert_eq!(payment.preferences.config_ids.as_deref(), Some(&["ppc_test_1".to_owned()][..]));
    assert_eq!(payment.routing_origin, Some(RoutingOrigin::Pinned));
    assert!(matches!(payment.next_action, Some(NextAction::ThreeDsForm { ref url, .. }) if url.ends_with("/abc")));

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("account_id", "acc_test_1")]));
    assert_eq!(
        body(&request),
        json!({
            "amount": 2500,
            "currency": "TRY",
            "price_id": "price_test_1",
            "installments": 3,
            "metadata": { "cart_id": "CART-1042" },
            "preferences": {
                "capture": "automatic",
                "card": { "authentication": "required" },
                "methodKinds": ["card", "wallet"],
                "channel": "mobile_app",
                "configIds": ["ppc_test_1"],
            },
        })
    );
}

#[tokio::test]
async fn retrieve_reads_one_payment() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/payments/pmt_test_1")).respond_with(ok(payment())).mount(&server).await;

    let payment = client(&server).payments().retrieve("pmt_test_1").await.unwrap();
    assert_eq!(payment.amount, 2500);
    assert_eq!(payment.currency, Currency::Try);
    assert_eq!(payment.customer_id, None);
    assert_eq!(payment.metadata["cart_id"], "CART-1042");
    assert_eq!(payment.charges, None);
    assert!(query(&only_request(&server).await).is_empty());
}

#[tokio::test]
async fn retrieve_with_sends_the_expansions() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1"))
        .respond_with(ok(expanded_payment()))
        .mount(&server)
        .await;

    let params = RetrievePayment::new()
        .include_charges(true)
        .include_routing_plans(true)
        .include_events(true)
        .include_customer(true)
        .account_id("acc_test_1");
    let payment = client(&server).payments().retrieve_with("pmt_test_1", params).await.unwrap();
    assert_eq!(payment.charges.unwrap()[0].id, "ch_test_1");
    assert_eq!(payment.latest_attempt.unwrap().decline_class, Some(DeclineClass::Soft));
    assert_eq!(payment.routing_plans.unwrap()[0].id, "rp_test_1");
    assert_eq!(payment.customer.unwrap()["id"], "cus_test_1");
    assert_eq!(payment.events.unwrap().len(), 1);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs([
            ("account_id", "acc_test_1"),
            ("include_charges", "true"),
            ("include_customer", "true"),
            ("include_events", "true"),
            ("include_routing_plans", "true"),
        ])
    );
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/payments")).respond_with(page(vec![payment()])).mount(&server).await;

    let params = ListPayments::new()
        .customer_id("cus_test_1")
        .product_id("prod_test_1")
        .page(2u32)
        .limit(50u32)
        .include_charges(false);
    let payments = client(&server).payments().list(params).await.unwrap();
    assert_eq!(payments.data[0].id, "pmt_test_1");
    assert_eq!(payments.total, 1);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs([("customer_id", "cus_test_1"), ("limit", "50"), ("page", "2"), ("product_id", "prod_test_1"),])
    );
}

fn declined() -> Value {
    let mut payment = payment();
    payment["status"] = json!("REQUIRES_PAYMENT_METHOD");
    payment["next_action"] = Value::Null;
    json!({
        "payment": payment,
        "confirmResult": {
            "ok": false,
            "results": [{ "kind": "declined", "raw": { "code": "51" } }],
            "latestResult": { "kind": "declined" },
            "latest_attempt": attempt(),
        },
    })
}

#[tokio::test]
async fn confirm_sends_a_card_and_reads_a_decline() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;

    let card = Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "123");
    let params = ConfirmPayment::new(PaymentMethodInput::card(card).save(true))
        .preferences(PaymentPreferences::new().capture(CaptureMethod::Manual))
        .payer_identity(PayerIdentity::new().ip_address(Some("203.0.113.9".to_owned())).user_agent(None));
    let confirmed = client(&server).payments().confirm("pmt_test_1", params).await.unwrap();
    let result = confirmed.confirm_result;
    assert!(!result.ok);
    assert_eq!(result.payment_next_action, None);
    assert_eq!(result.results.len(), 1);
    assert_eq!(result.latest_result.unwrap()["kind"], "declined");
    let attempt = result.latest_attempt.unwrap();
    assert_eq!(attempt.decline_code.as_deref(), Some("insufficient_funds"));
    assert!(attempt.retryable);
    assert_eq!(confirmed.payment.status, PaymentStatus::RequiresPaymentMethod);
    assert_eq!(confirmed.payment.next_action, None);

    let request = only_request(&server).await;
    assert!(!request.headers.contains_key("idempotency-key"));
    assert_eq!(
        body(&request),
        json!({
            "payment_method": {
                "type": "card",
                "data": { "name": "Ada Lovelace", "pan": "4242424242424242", "month": "12", "year": "2030", "cvv": "123" },
                "save": true,
            },
            "preferences": { "capture": "manual" },
            "payer_identity": { "ip_address": "203.0.113.9", "user_agent": null },
        })
    );
}

#[test]
fn payment_method_inputs_have_the_api_shape() {
    let cases = [
        (PaymentMethodInput::saved("pm_test_1"), json!({ "id": "pm_test_1" })),
        (PaymentMethodInput::HostedCard, json!({ "type": "card", "hosted": true })),
        (
            PaymentMethodInput::wallet(WalletInput::new(WalletBrand::CashAppPay).cashtag("$ada")),
            json!({ "type": "wallet", "data": { "brand": "cash_app_pay", "cashtag": "$ada" } }),
        ),
        (
            PaymentMethodInput::crypto(CryptoInput::new("usdc", "solana").refund_address("So1ana")).save(true),
            json!({
                "type": "crypto",
                "data": { "asset": "usdc", "network": "solana", "refund_address": "So1ana" },
                "save": true,
            }),
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(serde_json::to_value(&input).unwrap(), expected);
    }
}

#[test]
fn card_debug_hides_the_number_and_the_cvv() {
    let card = Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "987");
    let params = ConfirmPayment::new(PaymentMethodInput::card(card.clone()));
    for text in [format!("{card:?}"), format!("{params:?}")] {
        assert!(!text.contains("4242424242424242"), "{text}");
        assert!(!text.contains("424242"), "{text}");
        assert!(!text.contains("987"), "{text}");
        assert!(text.contains("****4242"), "{text}");
    }
    let short = Card::new("A", "4242", "1", "30", "12");
    assert!(!format!("{short:?}").contains("4242"));
}

#[test]
fn a_card_without_a_cvv_leaves_it_out() {
    let card = Card::without_cvv("Ada Lovelace", "4242424242424242", "12", "2030");
    assert_eq!(card.cvv, None);
    assert!(format!("{card:?}").contains("cvv: None"));
    assert_eq!(
        serde_json::to_value(PaymentMethodInput::card(card.clone())).unwrap(),
        json!({
            "type": "card",
            "data": { "name": "Ada Lovelace", "pan": "4242424242424242", "month": "12", "year": "2030" },
        })
    );
    assert_eq!(card.cvv("123"), Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "123"));
}

#[test]
fn create_preferences_leave_the_card_authentication_to_the_api() {
    let params = CreatePayment::new().preferences(CreatePaymentPreferences::new().card(CreateCardPreferences::new()));
    assert_eq!(serde_json::to_value(&params).unwrap(), json!({ "preferences": { "card": {} } }));

    let converted: CreatePaymentPreferences =
        PaymentPreferences::new().card(CardPreferences::new(CardAuthentication::Off)).into();
    assert_eq!(
        converted,
        CreatePaymentPreferences::new().card(CreateCardPreferences::new().authentication(CardAuthentication::Off))
    );
}

#[tokio::test]
async fn confirm_is_retried_with_an_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(failure(503, "Service unavailable", None))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;

    let params = ConfirmPayment::new(PaymentMethodInput::saved("pm_test_1"));
    let confirmed =
        client(&server).payments().confirm("pmt_test_1", params).idempotency_key("order-1042-confirm").await.unwrap();
    assert!(!confirmed.confirm_result.ok);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.headers["idempotency-key"], "order-1042-confirm");
    }
}

#[tokio::test]
async fn confirm_is_sent_once_without_an_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(failure(503, "Service unavailable", None))
        .mount(&server)
        .await;

    let params = ConfirmPayment::new(PaymentMethodInput::saved("pm_test_1"));
    let error = client(&server).payments().confirm("pmt_test_1", params).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Server);
    only_request(&server).await;
}

#[tokio::test]
async fn confirm_reads_every_next_action() {
    let actions = [
        json!({ "type": "redirect", "url": "https://pay.example/r" }),
        json!({ "type": "qr", "data": "qr-data", "expires_at": "2026-06-13T09:20:00.000Z" }),
        json!({
            "type": "push_transfer", "address": "So1ana", "asset": "usdc", "network": "solana",
            "amount": "25.000000", "expires_at": "2026-06-13T09:20:00.000Z",
        }),
        json!({ "type": "bank_app", "deeplink": "bank://pay" }),
    ];
    for action in actions {
        let server = MockServer::start().await;
        let mut reply = declined();
        reply["confirmResult"]["ok"] = json!(true);
        reply["confirmResult"]["paymentNextAction"] = action.clone();
        reply["payment"]["next_action"] = action.clone();
        Mock::given(method("POST")).respond_with(ok(reply)).mount(&server).await;

        let confirmed = client(&server)
            .payments()
            .confirm("pmt_test_1", ConfirmPayment::new(PaymentMethodInput::HostedCard))
            .await
            .unwrap();
        let next = confirmed.confirm_result.payment_next_action.unwrap();
        assert_eq!(next.kind(), action["type"].as_str().unwrap());
        assert_eq!(serde_json::to_value(&next).unwrap(), action);
        assert_eq!(confirmed.payment.next_action, Some(next.clone()));
        match next {
            NextAction::Redirect { url, .. } => assert_eq!(url, "https://pay.example/r"),
            NextAction::Qr { data, expires_at, .. } => {
                assert_eq!(data, "qr-data");
                assert!(expires_at.is_some());
            }
            NextAction::PushTransfer { amount, memo, .. } => {
                assert_eq!(amount, "25.000000");
                assert_eq!(memo, None);
            }
            NextAction::Unknown(value) => assert_eq!(value["deeplink"], "bank://pay"),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[tokio::test]
async fn capture_cancel_and_accept_post_to_their_routes() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ok(payment())).mount(&server).await;

    let payments = client(&server);
    let payments = payments.payments();
    payments.capture("pmt_test_1").await.unwrap();
    payments.cancel("pmt_test_1").await.unwrap();
    let accepted = payments.accept("pmt_test_1").await.unwrap();
    assert_eq!(accepted.id, "pmt_test_1");

    let requests = server.received_requests().await.unwrap();
    let paths: Vec<_> = requests.iter().map(|r| r.url.path().to_owned()).collect();
    assert_eq!(
        paths,
        ["/v1/payments/pmt_test_1/capture", "/v1/payments/pmt_test_1/cancel", "/v1/payments/pmt_test_1/accept",]
    );
    assert!(requests.iter().all(|r| r.body.is_empty()));
}

#[tokio::test]
async fn refund_sends_the_reason_and_the_destination() {
    let server = MockServer::start().await;
    let mut refunded = payment();
    refunded["status"] = json!("REFUNDED");
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/refund"))
        .respond_with(ok(refunded))
        .mount(&server)
        .await;

    let params = RefundPayment::new()
        .reason(RefundReason::Other)
        .reason_other("duplicate order")
        .destination(RefundDestinationInput::new("So1ana", "solana").asset("usdc"))
        .overpay_return(true);
    let payment = client(&server).payments().refund("pmt_test_1", params).await.unwrap();
    assert_eq!(payment.status, PaymentStatus::Refunded);

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({
            "reason": "OTHER",
            "reason_other": "duplicate order",
            "destination": { "address": "So1ana", "network": "solana", "asset": "usdc" },
            "overpay_return": true,
        })
    );
}

#[tokio::test]
async fn methods_lists_the_available_methods() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1/methods"))
        .respond_with(ok(json!({
            "methods": [
                { "method_key": "card:visa", "kind": "card", "label": "Visa", "customer_actions": ["three_ds"], "customer_countries": null },
                { "method_key": "wallet:cash_app_pay", "kind": "wallet", "label": "Cash App Pay", "customer_actions": ["redirect", "qr"], "customer_countries": ["US"] },
            ],
        })))
        .mount(&server)
        .await;

    let methods = client(&server).payments().methods("pmt_test_1").await.unwrap().methods;
    assert_eq!(methods[0].kind, MethodKind::Card);
    assert_eq!(methods[0].customer_countries, None);
    assert_eq!(methods[1].customer_actions, [CustomerAction::Redirect, CustomerAction::Qr]);
    assert_eq!(methods[1].customer_countries.as_deref(), Some(&["US".to_owned()][..]));
    only_request(&server).await;
}

fn timeline_page() -> Value {
    json!({
        "entries": [{
            "id": "tle_1",
            "type": "fallback.non_secure_started",
            "reason_code": null,
            "severity": "warning",
            "actor": "system",
            "params": { "provider": "stripe" },
            "occurred_at": "2026-06-13T09:09:18.120Z",
            "refs": {
                "charge_id": "ch_test_1", "attempt_no": 2, "routing_plan_id": "rp_test_1",
                "ingest_event_id": null, "provider_identifier": "stripe",
            },
            "default_text": { "title": "Retry without 3D Secure", "description": "The issuer soft declined." },
        }],
        "has_more": true,
    })
}

#[tokio::test]
async fn timeline_sends_the_cursor() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1/timeline"))
        .respond_with(ok(timeline_page()))
        .mount(&server)
        .await;

    let params = ListTimeline::new().limit(50u32).starting_after("tle_0");
    let timeline = client(&server).payments().timeline("pmt_test_1", params).await.unwrap();
    assert!(timeline.has_more);
    let entry = &timeline.entries[0];
    assert_eq!(entry.r#type, "fallback.non_secure_started");
    assert_eq!(entry.severity, TimelineSeverity::Warning);
    assert_eq!(entry.actor, TimelineActor::System);
    assert_eq!(entry.refs.attempt_no, Some(2));
    assert_eq!(entry.default_text.title, "Retry without 3D Secure");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs([("limit", "50"), ("starting_after", "tle_0")]));
}

#[tokio::test]
async fn the_public_client_reads_confirms_and_lists() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/payments/pmt_test_1")).respond_with(ok(payment())).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1/methods"))
        .respond_with(ok(json!({ "methods": [] })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1/timeline"))
        .respond_with(ok(timeline_page()))
        .mount(&server)
        .await;

    let client = public_client(&server);
    let payments = client.payments();
    assert_eq!(payments.retrieve("pmt_test_1").await.unwrap().amount, 2500);
    payments.retrieve_with("pmt_test_1", RetrievePayment::new().include_charges(true)).await.unwrap();
    let card = Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "123");
    payments.confirm("pmt_test_1", ConfirmPayment::new(card)).idempotency_key("checkout-pmt_test_1").await.unwrap();
    assert!(payments.methods("pmt_test_1").await.unwrap().methods.is_empty());
    payments.timeline("pmt_test_1", ListTimeline::new()).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 6, "the confirm is retried once");
    assert!(requests.iter().all(|r| r.headers["authorization"] == "Bearer pk_test_mock"));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = expanded_payment();
    newer["status"] = json!("ON_HOLD");
    newer["currency"] = json!("JPY");
    newer["routing_origin"] = json!("COPILOT");
    newer["preferences"]["capture"] = json!("deferred");
    newer["preferences"]["fraudScreen"] = json!(true);
    newer["next_action"] = json!({ "type": "bank_app", "deeplink": "bank://pay" });
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let payment = client(&server).payments().retrieve("pmt_test_1").await.unwrap();
    assert_eq!(payment.status, PaymentStatus::Unknown("ON_HOLD".into()));
    assert_eq!(payment.currency.as_str(), "JPY");
    assert_eq!(payment.routing_origin, Some(RoutingOrigin::Unknown("COPILOT".into())));
    assert_eq!(payment.preferences.capture, Some(CaptureMethod::Unknown("deferred".into())));
    assert_eq!(payment.next_action.unwrap().kind(), "bank_app");
}
