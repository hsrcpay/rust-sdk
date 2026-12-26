use std::collections::BTreeMap;

use hsrcpay::payments::{
    BrowserDriver, CardLookupParams, ConfirmPaymentParams, ConfirmPaymentParamsPayerIdentity,
    ConfirmPaymentParamsPaymentMethod, ConfirmPaymentParamsPaymentMethod1, ConfirmPaymentParamsPaymentMethod1Data,
    ConfirmPaymentParamsPaymentMethod1Data1, ConfirmPaymentParamsPaymentMethod1Data2,
    ConfirmPaymentParamsPaymentMethod1Data2Brand, ConfirmPaymentParamsPaymentMethod1Data3,
    ConfirmPaymentParamsPaymentMethod1Type, ConfirmPaymentParamsPaymentMethod2, ConfirmPaymentParamsPaymentMethod3,
    ConfirmPaymentParamsPreferences, ContinuePaymentParams, CreatePaymentParams, CreatePaymentParamsPreferences,
    CreatePaymentParamsPreferencesCapture, CreatePaymentParamsPreferencesCard,
    CreatePaymentParamsPreferencesCardAuthentication, CreatePaymentParamsPreferencesChannel,
    CreatePaymentParamsPreferencesMethodKind, ListPaymentsParams, ListPaymentsParamsCustomerOp,
    ListPaymentsParamsOrderBy, ListPaymentsParamsStatus, PaymentNextAction, PaymentPreparationRiskEntry,
    PaymentPreparationSource, PaymentPreparationStatus, PaymentProviderConfigFeeRuleCardOrigin, PaymentRoutingOrigin,
    PaymentStatus, PaymentTimelineEntryActor, PaymentTimelineEntrySeverity, PreparePaymentParams,
    PreparePaymentParamsPaymentMethod, RefundPaymentParams, RefundPaymentParamsDestination, RefundPaymentParamsReason,
    RetrievePaymentParams, TimelinePaymentParams,
};
use hsrcpay::{Currency, ErrorKind, Metadata};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::charges::{attempt, charge};
use crate::common::{
    assert_generated_idempotency_key, body, client, created, header, idempotency_key, ok, only_request, page, pairs,
    public_client, query, requests,
};
use crate::routing_plans::routing_plan;

pub fn payment() -> Value {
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
        "refunded_amount": 0,
        "purpose": "payment",
        "wallet_id": null,
        "wallet_amount": 0,
    })
}

fn expanded_payment() -> Value {
    let mut payment = payment();
    payment["charges"] = json!([charge()]);
    payment["latest_attempt"] = attempt();
    payment["routing_plans"] = json!([routing_plan()]);
    payment["customer"] = json!({ "object": "customer", "id": "cus_test_1" });
    payment["events"] = json!([{ "type": "payment.created" }]);
    payment["payment_method_summary"] = json!({ "method_key": "card:visa", "brand": "visa", "last4": "4242" });
    payment["platform_fee"] = json!({ "amount": 25, "currency": "TRY" });
    payment
}

fn card() -> ConfirmPaymentParamsPaymentMethod {
    let data =
        ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030").cvv("123");
    ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(ConfirmPaymentParamsPaymentMethod1::new(
        ConfirmPaymentParamsPaymentMethod1Type::Card,
        ConfirmPaymentParamsPaymentMethod1Data::ConfirmPaymentParamsPaymentMethod1Data1(data),
    ))
}

fn confirm_card() -> ConfirmPaymentParams {
    ConfirmPaymentParams::new().payment_method(card())
}

fn preparation() -> Value {
    json!({
        "object": "payment_preparation",
        "id": "pprep_test_1",
        "payment_id": "pmt_test_1",
        "status": "open",
        "source": "server",
        "card": {
            "brand": "visa", "network": "visa", "funding": "credit", "origin": "domestic", "issuer": "Bank",
            "issuer_country": "TR", "bin": "424242", "last4": "4242", "exp_month": 12, "exp_year": 2030,
        },
        "risk": {
            "card_country": "TR", "ip_country": "TR", "country_match": true,
            "entry": "merchant_form", "entry_origin": "https://shop.example.com",
        },
        "options": { "installments": [1, 3, 6], "three_ds_required": false },
        "route_preview": { "drivers": ["stripe"], "popup": false },
        "amount": 2500,
        "currency": "TRY",
        "expires_at": "2026-06-13T09:24:18.120Z",
        "used_at": null,
        "created_at": "2026-06-13T09:09:18.120Z",
    })
}

#[tokio::test]
async fn create_sends_the_body_the_account_and_an_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/payments")).respond_with(created(payment())).mount(&server).await;

    let mut metadata = Metadata::new();
    metadata.insert("cart_id".into(), json!("CART-1042"));
    let params = CreatePaymentParams::new()
        .account_id("acc_test_1")
        .amount(2500)
        .currency(Currency::Try)
        .price_id("price_test_1")
        .installments(3)
        .metadata(metadata)
        .preferences(
            CreatePaymentParamsPreferences::new()
                .capture(CreatePaymentParamsPreferencesCapture::Automatic)
                .card(
                    CreatePaymentParamsPreferencesCard::new()
                        .authentication(CreatePaymentParamsPreferencesCardAuthentication::Required),
                )
                .method_kinds([
                    CreatePaymentParamsPreferencesMethodKind::Card,
                    CreatePaymentParamsPreferencesMethodKind::Wallet,
                ])
                .channel(CreatePaymentParamsPreferencesChannel::MobileApp)
                .config_ids(["ppc_test_1".to_owned()]),
        );
    let payment = client(&server).payments().create(params).await.unwrap();
    assert_eq!(payment.status, PaymentStatus::RequiresAction);
    assert_eq!(payment.amount, 2500.0);
    assert_eq!(payment.preferences["capture"], "manual");
    assert_eq!(payment.preferences["configIds"], json!(["ppc_test_1"]));
    assert_eq!(payment.routing_origin, Some(PaymentRoutingOrigin::Pinned));
    assert!(
        matches!(payment.next_action, Some(PaymentNextAction::ThreeDsForm(ref form)) if form.url.ends_with("/abc"))
    );

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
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

#[test]
fn create_preferences_leave_unset_fields_out() {
    let params = CreatePaymentParams::new()
        .preferences(CreatePaymentParamsPreferences::new().card(CreatePaymentParamsPreferencesCard::new()));
    assert_eq!(serde_json::to_value(&params).unwrap(), json!({ "preferences": { "card": {} } }));
    let params = CreatePaymentParams::new().account_id("acc_test_1");
    assert_eq!(serde_json::to_value(&params).unwrap(), json!({}), "the account goes in the query");
}

#[tokio::test]
async fn retrieve_reads_one_payment() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/payments/pmt_test_1")).respond_with(ok(payment())).mount(&server).await;

    let payment = client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap();
    assert_eq!(payment.currency, Currency::Try);
    assert_eq!(payment.customer_id, None);
    assert_eq!(payment.metadata.unwrap()["cart_id"], "CART-1042");
    assert_eq!(payment.charges, None);
    let request = only_request(&server).await;
    assert!(query(&request).is_empty());
    assert_eq!(idempotency_key(&request), None);
}

#[tokio::test]
async fn retrieve_sends_the_expansions() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1"))
        .respond_with(ok(expanded_payment()))
        .mount(&server)
        .await;

    let params = RetrievePaymentParams::new()
        .include_charges(true)
        .include_routing_plans(true)
        .include_events(true)
        .include_customer(true)
        .include_payment_method(false)
        .account_id("acc_test_1");
    let payment = client(&server).payments().retrieve("pmt_test_1", params).await.unwrap();
    assert_eq!(payment.charges.unwrap()[0].id, "ch_test_1");
    assert_eq!(payment.latest_attempt.unwrap().decline_class.as_deref(), Some("soft"));
    assert_eq!(payment.routing_plans.unwrap()[0].id, "rp_test_1");
    assert_eq!(payment.customer.unwrap()["id"], "cus_test_1");
    assert_eq!(payment.events.unwrap().len(), 1);
    assert_eq!(payment.payment_method_summary.unwrap().last4.as_deref(), Some("4242"));
    assert_eq!(payment.platform_fee.unwrap().amount, 25.0);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("account_id", "acc_test_1"),
            ("include_charges", "true"),
            ("include_customer", "true"),
            ("include_events", "true"),
            ("include_payment_method", "false"),
            ("include_routing_plans", "true"),
        ])
    );
}

#[tokio::test]
async fn list_sends_the_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/payments")).respond_with(page(vec![payment()])).mount(&server).await;

    let params = ListPaymentsParams::new()
        .customer_id("cus_test_1")
        .product_id("prod_test_1")
        .status(ListPaymentsParamsStatus::List(vec!["SUCCEEDED".into(), "REFUNDED".into()]))
        .routing_origin(ListPaymentsParamsStatus::String("POLICY".into()))
        .customer("ada")
        .customer_op(ListPaymentsParamsCustomerOp::Contains)
        .amount_eq(2500)
        .order_by(ListPaymentsParamsOrderBy::UpdatedAt)
        .include_charges(false);
    let payments = client(&server).payments().list(params).await.unwrap();
    assert_eq!(payments.data[0].id, "pmt_test_1");
    assert_eq!(payments.total, 1);

    let request = only_request(&server).await;
    assert_eq!(
        query(&request),
        pairs(&[
            ("amount_eq", "2500"),
            ("customer", "ada"),
            ("customer_id", "cus_test_1"),
            ("customer_op", "contains"),
            ("include_charges", "false"),
            ("order_by", "updated_at"),
            ("product_id", "prod_test_1"),
            ("routing_origin", "POLICY"),
            ("status", "REFUNDED"),
            ("status", "SUCCEEDED"),
        ])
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

    let ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(method_input) = card() else {
        unreachable!()
    };
    let params = ConfirmPaymentParams::new()
        .payment_method(ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(method_input.save(true)))
        .preferences(ConfirmPaymentParamsPreferences::new().capture(CreatePaymentParamsPreferencesCapture::Manual))
        .payer_identity(
            ConfirmPaymentParamsPayerIdentity::new().ip_address(Some("203.0.113.9".to_owned())).user_agent(None),
        );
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
    assert_generated_idempotency_key(&request);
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
    use ConfirmPaymentParamsPaymentMethod as Input;
    use ConfirmPaymentParamsPaymentMethod1Data as Data;

    let wallet = ConfirmPaymentParamsPaymentMethod1::new(
        ConfirmPaymentParamsPaymentMethod1Type::Wallet,
        Data::ConfirmPaymentParamsPaymentMethod1Data2(
            ConfirmPaymentParamsPaymentMethod1Data2::new(ConfirmPaymentParamsPaymentMethod1Data2Brand::CashAppPay)
                .cashtag("$ada"),
        ),
    );
    let crypto = ConfirmPaymentParamsPaymentMethod1::new(
        ConfirmPaymentParamsPaymentMethod1Type::Crypto,
        Data::ConfirmPaymentParamsPaymentMethod1Data3(
            ConfirmPaymentParamsPaymentMethod1Data3::new("usdc", "solana").refund_address("So1ana"),
        ),
    );
    let no_cvv = ConfirmPaymentParamsPaymentMethod1::new(
        ConfirmPaymentParamsPaymentMethod1Type::Card,
        Data::ConfirmPaymentParamsPaymentMethod1Data1(ConfirmPaymentParamsPaymentMethod1Data1::new(
            "Ada",
            "4242424242424242",
            "12",
            "2030",
        )),
    );
    let cases = [
        (
            Input::ConfirmPaymentParamsPaymentMethod3(ConfirmPaymentParamsPaymentMethod3::new("pm_test_1")),
            json!({ "id": "pm_test_1" }),
        ),
        (
            Input::ConfirmPaymentParamsPaymentMethod2(ConfirmPaymentParamsPaymentMethod2::new("card", true)),
            json!({ "type": "card", "hosted": true }),
        ),
        (
            Input::ConfirmPaymentParamsPaymentMethod1(wallet),
            json!({ "type": "wallet", "data": { "brand": "cash_app_pay", "cashtag": "$ada" } }),
        ),
        (
            Input::ConfirmPaymentParamsPaymentMethod1(crypto),
            json!({ "type": "crypto", "data": { "asset": "usdc", "network": "solana", "refund_address": "So1ana" } }),
        ),
        (
            Input::ConfirmPaymentParamsPaymentMethod1(no_cvv),
            json!({ "type": "card", "data": { "name": "Ada", "pan": "4242424242424242", "month": "12", "year": "2030" } }),
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(
            serde_json::to_value(ConfirmPaymentParams::new().payment_method(input)).unwrap()["payment_method"],
            expected
        );
    }
}

#[tokio::test]
async fn confirm_is_retried_with_one_generated_idempotency_key() {
    let server = MockServer::start().await;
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

    let confirmed = client(&server).payments().confirm("pmt_test_1", confirm_card()).await.unwrap();
    assert!(!confirmed.confirm_result.ok);

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    assert_generated_idempotency_key(&sent[0]);
    assert_eq!(idempotency_key(&sent[0]), idempotency_key(&sent[1]));
}

#[tokio::test]
async fn confirm_sends_the_given_idempotency_key_on_every_attempt() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(502)).up_to_n_times(1).mount(&server).await;
    Mock::given(method("POST")).respond_with(ok(declined())).mount(&server).await;

    client(&server)
        .payments()
        .confirm("pmt_test_1", confirm_card())
        .idempotency_key("order-1042-confirm")
        .await
        .unwrap();

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|request| idempotency_key(request).as_deref() == Some("order-1042-confirm")));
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
        json!({
            "type": "client_confirm", "charge_id": "chg_test_1", "driver": "stripe", "public_key": "pk_test_stripe",
            "params": { "client_secret": "pi_secret" },
        }),
        json!({ "type": "bank_app", "deeplink": "bank://pay" }),
    ];
    for action in actions {
        let server = MockServer::start().await;
        let mut reply = declined();
        reply["payment"]["next_action"] = action.clone();
        reply["confirmResult"]["ok"] = json!(true);
        reply["confirmResult"]["paymentNextAction"] = action.clone();
        Mock::given(method("POST")).respond_with(ok(reply)).mount(&server).await;

        let confirmed = client(&server).payments().confirm("pmt_test_1", confirm_card()).await.unwrap();
        assert_eq!(confirmed.confirm_result.payment_next_action, Some(action.clone()));
        match confirmed.payment.next_action.unwrap() {
            PaymentNextAction::Redirect(redirect) => assert_eq!(redirect.url, "https://pay.example/r"),
            PaymentNextAction::Qr(qr) => {
                assert_eq!(qr.data, "qr-data");
                assert!(qr.expires_at.is_some());
            }
            PaymentNextAction::PushTransfer(transfer) => {
                assert_eq!(transfer.amount, "25.000000");
                assert_eq!(transfer.memo, None);
            }
            PaymentNextAction::ClientConfirm(client_confirm) => {
                assert_eq!(client_confirm.charge_id, "chg_test_1");
                assert_eq!(client_confirm.driver, BrowserDriver::Stripe);
                assert_eq!(client_confirm.public_key.as_deref(), Some("pk_test_stripe"));
                assert_eq!(client_confirm.params["client_secret"], "pi_secret");
            }
            PaymentNextAction::Unknown => assert_eq!(action["type"], "bank_app"),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[tokio::test]
async fn confirm_sends_a_preparation_the_installments_and_the_drivers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/confirm"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;

    let params = ConfirmPaymentParams::new()
        .preparation_id("pprep_test_1")
        .installments(3)
        .drivers(vec![BrowserDriver::Stripe, BrowserDriver::Razorpay]);
    client(&server).payments().confirm("pmt_test_1", params).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(
        body(&request),
        json!({ "preparation_id": "pprep_test_1", "installments": 3, "drivers": ["stripe", "razorpay"] })
    );
}

#[tokio::test]
async fn prepare_sends_the_card_and_reads_the_preparation() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/prepare"))
        .respond_with(ok(preparation()))
        .mount(&server)
        .await;

    let data =
        ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030").cvv("123");
    let params = PreparePaymentParams::new(PreparePaymentParamsPaymentMethod::new("card", data).save(true))
        .drivers(vec![BrowserDriver::Stripe]);
    let prepared = client(&server).payments().prepare("pmt_test_1", params).await.unwrap();
    assert_eq!(prepared.id, "pprep_test_1");
    assert_eq!(prepared.status, PaymentPreparationStatus::Open);
    assert_eq!(prepared.source, PaymentPreparationSource::Server);
    assert_eq!(prepared.card.origin, Some(PaymentProviderConfigFeeRuleCardOrigin::Domestic));
    assert_eq!(prepared.card.last4.as_deref(), Some("4242"));
    assert_eq!(prepared.risk.country_match, Some(true));
    assert_eq!(prepared.risk.entry, PaymentPreparationRiskEntry::MerchantForm);
    assert_eq!(prepared.risk.entry_origin.as_deref(), Some("https://shop.example.com"));
    assert_eq!(prepared.options.installments, [1, 3, 6]);
    assert_eq!(prepared.route_preview.drivers, [BrowserDriver::Stripe]);
    assert!(!prepared.route_preview.popup);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({
            "payment_method": {
                "type": "card",
                "data": { "name": "Ada Lovelace", "pan": "4242424242424242", "month": "12", "year": "2030", "cvv": "123" },
                "save": true,
            },
            "drivers": ["stripe"],
        })
    );
}

#[tokio::test]
async fn public_prepare_sends_the_card_with_the_publishable_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/prepare"))
        .respond_with(ok(preparation()))
        .mount(&server)
        .await;

    let data = ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030");
    let params = PreparePaymentParams::new(PreparePaymentParamsPaymentMethod::new("card", data));
    let prepared = public_client(&server).payments().prepare("pmt_test_1", params).await.unwrap();
    assert_eq!(prepared.risk.entry, PaymentPreparationRiskEntry::MerchantForm);

    let request = only_request(&server).await;
    assert_eq!(header(&request, "authorization").as_deref(), Some("Bearer pk_test_mock"));
    assert_generated_idempotency_key(&request);
}

#[tokio::test]
async fn preparations_retrieve_reads_one_preparation() {
    let server = MockServer::start().await;
    let mut unknown = preparation();
    unknown["status"] = json!("archived");
    unknown["card"] = json!({
        "brand": null, "network": null, "funding": null, "origin": null, "issuer": null, "issuer_country": null,
        "bin": null, "last4": null, "exp_month": null, "exp_year": null,
    });
    Mock::given(method("GET"))
        .and(path("/v1/payments/pmt_test_1/preparations/pprep_test_1"))
        .respond_with(ok(unknown))
        .mount(&server)
        .await;

    let read = client(&server).payments().preparations().retrieve("pmt_test_1", "pprep_test_1").await.unwrap();
    assert_eq!(read.status, PaymentPreparationStatus::Unknown("archived".into()));
    assert_eq!(read.card.origin, None);
    assert_eq!(read.used_at, None);
    only_request(&server).await;
}

#[tokio::test]
async fn continue_sends_the_charge_the_provider_return_and_the_drivers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/continue"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;

    let provider_return = BTreeMap::from([("razorpay_payment_id".to_owned(), "pay_1".to_owned())]);
    let params = ContinuePaymentParams::new("chg_test_1").provider_return(provider_return).drivers(vec![]);
    let continued = client(&server).payments().r#continue("pmt_test_1", params).await.unwrap();
    assert!(!continued.confirm_result.ok);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(
        body(&request),
        json!({ "charge_id": "chg_test_1", "provider_return": { "razorpay_payment_id": "pay_1" }, "drivers": [] })
    );
}

#[tokio::test]
async fn the_public_client_continues() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/pmt_test_1/continue"))
        .respond_with(ok(declined()))
        .mount(&server)
        .await;

    public_client(&server).payments().r#continue("pmt_test_1", ContinuePaymentParams::new("chg_test_1")).await.unwrap();

    let request = only_request(&server).await;
    assert_eq!(request.headers["authorization"], "Bearer pk_test_mock");
    assert_eq!(body(&request), json!({ "charge_id": "chg_test_1" }));
}

#[tokio::test]
async fn lookup_card_sends_the_bin_and_reads_the_card_facts() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/payments/card_lookup"))
        .respond_with(ok(json!({
            "object": "card_lookup",
            "bin": "424242",
            "card": {
                "brand": "Visa", "network": "visa", "funding": "credit", "origin": "domestic", "issuer": "Bank",
                "issuer_country": "TR",
            },
            "options": { "installments": [2, 3], "three_ds_required": false },
            "payable": true,
            "amount": 2500,
            "currency": "TRY",
            "payment_id": null,
        })))
        .mount(&server)
        .await;

    let params = CardLookupParams::new("42424242")
        .account_id("acc_test_1")
        .amount(2500)
        .currency("TRY")
        .drivers(vec![BrowserDriver::Stripe]);
    let lookup = client(&server).payments().lookup_card(params).await.unwrap();
    assert_eq!(lookup.bin, "424242");
    assert_eq!(lookup.card.network.as_deref(), Some("visa"));
    assert_eq!(lookup.card.origin, Some(PaymentProviderConfigFeeRuleCardOrigin::Domestic));
    assert_eq!(lookup.options.installments, [2, 3]);
    assert!(lookup.payable);
    assert_eq!(lookup.amount, 2500.0);
    assert_eq!(lookup.payment_id, None);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_test_1")]));
    assert_eq!(body(&request), json!({ "bin": "42424242", "amount": 2500, "currency": "TRY", "drivers": ["stripe"] }));
}

#[tokio::test]
async fn lookup_card_refuses_a_full_card_number_without_repeating_it() {
    let server = MockServer::start().await;
    let error = client(&server).payments().lookup_card(CardLookupParams::new("4242424242424242")).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(text.contains("bin must match"), "{text}");
        assert!(!text.contains("4242"), "{text}");
    }
    assert!(requests(&server).await.is_empty(), "nothing was sent");
}

#[tokio::test]
async fn confirm_checks_the_card_fields_before_sending() {
    let server = MockServer::start().await;
    let card = ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "13", "2030").cvv("12");
    let method =
        ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(ConfirmPaymentParamsPaymentMethod1::new(
            ConfirmPaymentParamsPaymentMethod1Type::Card,
            ConfirmPaymentParamsPaymentMethod1Data::ConfirmPaymentParamsPaymentMethod1Data1(card),
        ));
    let params = ConfirmPaymentParams::new().payment_method(method);
    let error = client(&server).payments().confirm("pmt_test_1", params).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    let text = error.to_string();
    assert!(text.contains("payment_method.data.month must match"), "{text}");
    assert!(text.contains("payment_method.data.cvv must match"), "{text}");
    assert!(!text.contains("4242"), "{text}");
    assert!(requests(&server).await.is_empty(), "nothing was sent");
}

#[tokio::test]
async fn capture_cancel_and_accept_post_to_their_routes() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ok(payment())).mount(&server).await;

    let client = client(&server);
    let payments = client.payments();
    payments.capture("pmt_test_1").await.unwrap();
    payments.cancel("pmt_test_1").await.unwrap();
    let accepted = payments.accept("pmt_test_1").await.unwrap();
    assert_eq!(accepted.id, "pmt_test_1");

    let sent = requests(&server).await;
    let paths: Vec<_> = sent.iter().map(|r| r.url.path().to_owned()).collect();
    assert_eq!(
        paths,
        ["/v1/payments/pmt_test_1/capture", "/v1/payments/pmt_test_1/cancel", "/v1/payments/pmt_test_1/accept"]
    );
    for request in &sent {
        assert!(request.body.is_empty());
        assert_eq!(header(request, "content-type"), None);
        assert_generated_idempotency_key(request);
    }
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

    let params = RefundPaymentParams::new()
        .reason(RefundPaymentParamsReason::Other)
        .reason_other("duplicate order")
        .destination(RefundPaymentParamsDestination::new("So1ana", "solana").asset("usdc"))
        .overpay_return(true);
    let payment = client(&server).payments().refund("pmt_test_1", params).await.unwrap();
    assert_eq!(payment.status, PaymentStatus::Refunded);

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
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
    assert_eq!(methods[0].kind, "card");
    assert_eq!(methods[0].customer_countries, None);
    assert_eq!(methods[1].customer_actions, ["redirect", "qr"]);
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

    let params = TimelinePaymentParams::new().limit(50).starting_after("tle_0");
    let timeline = client(&server).payments().timeline("pmt_test_1", params).await.unwrap();
    assert!(timeline.has_more);
    let entry = &timeline.entries[0];
    assert_eq!(entry.r#type, "fallback.non_secure_started");
    assert_eq!(entry.severity, PaymentTimelineEntrySeverity::Warning);
    assert_eq!(entry.actor, PaymentTimelineEntryActor::System);
    assert_eq!(entry.refs.attempt_no, Some(2.0));
    assert_eq!(entry.default_text.title, "Retry without 3D Secure");

    let request = only_request(&server).await;
    assert_eq!(query(&request), pairs(&[("limit", "50"), ("starting_after", "tle_0")]));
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
    assert_eq!(payments.retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap().amount, 2500.0);
    payments.retrieve("pmt_test_1", RetrievePaymentParams::new().include_charges(true)).await.unwrap();
    payments.confirm("pmt_test_1", confirm_card()).idempotency_key("checkout-pmt_test_1").await.unwrap();
    assert!(payments.methods("pmt_test_1").await.unwrap().methods.is_empty());
    payments.timeline("pmt_test_1", TimelinePaymentParams::new()).await.unwrap();

    let sent = requests(&server).await;
    assert_eq!(sent.len(), 6, "the confirm is retried once");
    assert!(sent.iter().all(|r| r.headers["authorization"] == "Bearer pk_test_mock"));
    assert!(sent.iter().all(|r| r.headers["hsrcpay-version"] == "2026-12-19"));
}

#[tokio::test]
async fn a_newer_api_does_not_break_reading() {
    let server = MockServer::start().await;
    let mut newer = payment();
    newer["status"] = json!("ON_HOLD");
    newer["currency"] = json!("XAU");
    newer["routing_origin"] = json!("COPILOT");
    newer["preferences"]["fraudScreen"] = json!(true);
    newer["next_action"] = json!({ "type": "bank_app", "deeplink": "bank://pay" });
    newer["a_new_field"] = json!({ "nested": true });
    Mock::given(method("GET")).respond_with(ok(newer)).mount(&server).await;

    let payment = client(&server).payments().retrieve("pmt_test_1", RetrievePaymentParams::new()).await.unwrap();
    assert_eq!(payment.status, PaymentStatus::Unknown("ON_HOLD".into()));
    assert_eq!(payment.currency.as_str(), "XAU");
    assert_eq!(payment.routing_origin, Some(PaymentRoutingOrigin::Unknown("COPILOT".into())));
    assert_eq!(payment.preferences["fraudScreen"], true);
    assert_eq!(payment.next_action, Some(PaymentNextAction::Unknown));
}

#[test]
fn card_debug_hides_the_number_and_the_cvv() {
    let card =
        ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030").cvv("123");
    let text = format!("{card:?}");
    assert!(text.contains("Ada Lovelace"), "{text}");
    assert!(!text.contains("4242424242424242") && !text.contains("\"123\""), "{text}");
    assert!(text.contains("[redacted]"), "{text}");
}
