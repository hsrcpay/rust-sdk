use hsrcpay::Currency;
use hsrcpay::checkout_sessions::UseCheckoutWalletParams;
use hsrcpay::payments::{ApplyWalletPaymentParams, RefundPaymentParams, RefundPaymentParamsRefundTo};
use hsrcpay::wallet_gift_codes::{CreateWalletGiftCodeParams, DisableWalletGiftCodeParams, ListWalletGiftCodesParams};
use hsrcpay::wallets::{
    CaptureWalletHoldParams, CreateWalletHoldParams, CreateWalletParams, CreditWalletParams, CreditWalletParamsGrant,
    CreditWalletParamsGrantKind, DebitWalletParams, ListWalletHoldsParams, ListWalletTransactionsParams,
    ListWalletsParams, RedeemWalletGiftCodeParams, ReverseWalletTransactionParams, TransferCreditsToWalletParams,
    UpdateWalletAutoTopUpParams, UpdateWalletParams, WalletHoldStatus, WalletStatementParams, WalletStatus,
    WalletTransactionType,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::checkout_sessions::checkout_session;
use crate::common::{
    assert_generated_idempotency_key, body, client, created, ok, only_request, page, pairs, public_client, query,
};
use crate::payments::payment;

const T: &str = "2026-06-13T09:09:18.120Z";

async fn serve(verb: &str, route: &str, reply: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method(verb)).and(path(route)).respond_with(reply).mount(&server).await;
    server
}

fn wallet(status: &str) -> Value {
    json!({
        "object": "wallet", "id": "wal_1", "account_id": "acc_1", "customer_id": "cus_1", "currency": "TRY",
        "name": null, "status": status, "balance": "5000", "held": "1000", "available": "4000", "granted": "0",
        "sequence": 3, "metadata": {}, "archived_at": null, "created_at": T, "updated_at": T,
    })
}

fn transaction(kind: &str) -> Value {
    json!({
        "object": "wallet_transaction", "id": "wtx_1", "wallet_id": "wal_1", "sequence": 4, "type": kind,
        "amount": "1000", "balance_after": "6000", "held_after": "1000", "hold_id": null,
        "reverses_transaction_id": null, "allocations": [{ "grant_id": "wgr_1", "amount": "500" }], "origin": "api",
        "customer_id": "cus_1", "idempotency_key": "order-1", "source_type": null, "source_id": null,
        "description": null, "metadata": {}, "created_at": T,
    })
}

fn hold(status: &str) -> Value {
    json!({
        "object": "wallet_hold", "id": "who_1", "wallet_id": "wal_1", "amount": "1000", "captured_amount": "0",
        "status": status, "origin": "api", "idempotency_key": "booking-1", "source_type": null, "source_id": null,
        "description": null, "metadata": {}, "expires_at": null, "closed_at": null, "created_at": T, "updated_at": T,
    })
}

fn auto_top_up() -> Value {
    json!({
        "object": "wallet_auto_top_up", "id": "wat_1", "wallet_id": "wal_1", "account_id": "acc_1",
        "payment_method_id": "pm_1", "threshold": "1000", "amount": "5000", "monthly_limit": null,
        "charged_this_month": "0", "status": "active", "failure_count": 0, "failure_code": null,
        "next_attempt_at": null, "payment_id": null, "created_at": T, "updated_at": T,
    })
}

fn gift_code() -> Value {
    json!({
        "object": "wallet_gift_code", "id": "wgc_1", "account_id": "acc_1", "code_last4": "9XYZ", "currency": "TRY",
        "amount": "1000", "grant_kind": null, "credit_expires_at": null, "expires_at": null, "status": "active",
        "redeemed_wallet_id": null, "redeemed_at": null, "metadata": {}, "created_at": T, "updated_at": T,
    })
}

#[tokio::test]
async fn create_sends_the_account_in_the_query() {
    let server = serve("POST", "/v1/wallets", created(wallet("active"))).await;
    let params = CreateWalletParams::new(Currency::Try).account_id("acc_1").customer_id("cus_1");
    let created = client(&server).wallets().create(params).await.unwrap();
    assert_eq!(created.available, "4000");

    let request = only_request(&server).await;
    assert_generated_idempotency_key(&request);
    assert_eq!(query(&request), pairs(&[("account_id", "acc_1")]));
    assert_eq!(body(&request), json!({ "currency": "TRY", "customer_id": "cus_1" }));
}

#[tokio::test]
async fn retrieve_list_and_update() {
    let server = serve("GET", "/v1/wallets/wal_1", ok(wallet("active"))).await;
    assert_eq!(client(&server).wallets().retrieve("wal_1").await.unwrap().status, WalletStatus::Active);

    let server = serve("GET", "/v1/wallets", page(vec![wallet("active")])).await;
    let params = ListWalletsParams::new().customer_id("cus_1").status(WalletStatus::Active);
    assert_eq!(client(&server).wallets().list(params).await.unwrap().data.len(), 1);
    assert_eq!(query(&only_request(&server).await), pairs(&[("customer_id", "cus_1"), ("status", "active")]));

    let server = serve("PATCH", "/v1/wallets/wal_1", ok(wallet("active"))).await;
    client(&server).wallets().update("wal_1", UpdateWalletParams::new().name(None)).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "name": null }));
}

#[tokio::test]
async fn status_changes_post_to_their_routes() {
    for (action, status) in [("freeze", "frozen"), ("unfreeze", "active"), ("archive", "archived")] {
        let server = serve("POST", &format!("/v1/wallets/wal_1/{action}"), ok(wallet(status))).await;
        let client = client(&server);
        let wallets = client.wallets();
        let changed = match action {
            "freeze" => wallets.freeze("wal_1").await,
            "unfreeze" => wallets.unfreeze("wal_1").await,
            _ => wallets.archive("wal_1").await,
        };
        assert_eq!(changed.unwrap().status, WalletStatus::from(status));
        only_request(&server).await;
    }
}

#[tokio::test]
async fn movements_send_the_amount_and_the_key() {
    let server = serve("POST", "/v1/wallets/wal_1/credit", ok(transaction("credit"))).await;
    let params = CreditWalletParams::new(1000, "order-1")
        .grant(CreditWalletParamsGrant::new(CreditWalletParamsGrantKind::Promotion));
    let row = client(&server).wallets().credit("wal_1", params).await.unwrap();
    assert_eq!(row.r#type, WalletTransactionType::Credit);
    assert_eq!(row.allocations[0].amount, "500");
    assert_eq!(
        body(&only_request(&server).await),
        json!({ "amount": 1000, "idempotency_key": "order-1", "grant": { "kind": "promotion" } })
    );

    let server = serve("POST", "/v1/wallets/wal_1/debit", ok(transaction("debit"))).await;
    client(&server).wallets().debit("wal_1", DebitWalletParams::new(1000, "order-1")).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "amount": 1000, "idempotency_key": "order-1" }));

    let server = serve("POST", "/v1/wallets/wal_1/transfer-credits", ok(transaction("credit"))).await;
    let params = TransferCreditsToWalletParams::new(1000, "order-1");
    client(&server).wallets().transfer_credits("wal_1", params).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "amount": 1000, "idempotency_key": "order-1" }));

    let server = serve("POST", "/v1/wallets/wal_1/redeem", ok(transaction("credit"))).await;
    client(&server).wallets().redeem("wal_1", RedeemWalletGiftCodeParams::new("ABCD")).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "code": "ABCD" }));
}

#[tokio::test]
async fn the_ledger_is_listed_reversed_and_summed() {
    let server = serve("GET", "/v1/wallets/wal_1/transactions", page(vec![transaction("credit")])).await;
    let params = ListWalletTransactionsParams::new().from("2026-06-01");
    client(&server).wallets().transactions().list("wal_1", params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("from", "2026-06-01")]));

    let server = serve("POST", "/v1/wallets/wal_1/transactions/wtx_1/reverse", ok(transaction("reversal"))).await;
    let params = ReverseWalletTransactionParams::new("undo-1").amount(400);
    client(&server).wallets().transactions().reverse("wal_1", "wtx_1", params).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "amount": 400, "idempotency_key": "undo-1" }));

    let statement = json!({
        "object": "wallet_statement", "wallet_id": "wal_1", "currency": "TRY", "from": null, "to": null,
        "opening_balance": "0", "closing_balance": "5000", "credited": "6000", "debited": "1000", "expired": "0",
        "reversed": "0", "transaction_count": 2,
    });
    let server = serve("GET", "/v1/wallets/wal_1/statement", ok(statement)).await;
    let read = client(&server).wallets().statement("wal_1", WalletStatementParams::new()).await.unwrap();
    assert_eq!(read.closing_balance, "5000");

    let grant = json!({
        "object": "wallet_grant", "id": "wgr_1", "wallet_id": "wal_1", "kind": "promotion", "amount": "500",
        "remaining": "200", "expires_at": null, "created_at": T,
    });
    let server = serve("GET", "/v1/wallets/wal_1/grants", ok(json!([grant]))).await;
    assert_eq!(client(&server).wallets().grants().list("wal_1").await.unwrap()[0].remaining, "200");
}

#[tokio::test]
async fn holds_are_created_read_captured_and_released() {
    let server = serve("POST", "/v1/wallets/wal_1/holds", created(hold("open"))).await;
    client(&server).wallets().holds().create("wal_1", CreateWalletHoldParams::new(1000, "booking-1")).await.unwrap();
    assert_eq!(body(&only_request(&server).await), json!({ "amount": 1000, "idempotency_key": "booking-1" }));

    let server = serve("GET", "/v1/wallets/wal_1/holds/who_1", ok(hold("open"))).await;
    client(&server).wallets().holds().retrieve("wal_1", "who_1").await.unwrap();

    let server = serve("GET", "/v1/wallets/wal_1/holds", page(vec![hold("open")])).await;
    let params = ListWalletHoldsParams::new().status(WalletHoldStatus::Open);
    client(&server).wallets().holds().list("wal_1", params).await.unwrap();
    assert_eq!(query(&only_request(&server).await), pairs(&[("status", "open")]));

    let server = serve("POST", "/v1/wallets/wal_1/holds/who_1/capture", ok(hold("captured"))).await;
    let params = CaptureWalletHoldParams::new().amount(600);
    let captured = client(&server).wallets().holds().capture("wal_1", "who_1", params).await.unwrap();
    assert_eq!(captured.status, WalletHoldStatus::Captured);
    assert_eq!(body(&only_request(&server).await), json!({ "amount": 600 }));

    let server = serve("POST", "/v1/wallets/wal_1/holds/who_1/release", ok(hold("released"))).await;
    client(&server).wallets().holds().release("wal_1", "who_1").await.unwrap();
}

#[tokio::test]
async fn automatic_top_up_is_set_read_and_removed() {
    let route = "/v1/wallets/wal_1/auto-top-up";
    let server = serve("PUT", route, ok(auto_top_up())).await;
    let params = UpdateWalletAutoTopUpParams::new("pm_1", 1000, 5000);
    let set = client(&server).wallets().auto_top_up().update("wal_1", params).await.unwrap();
    assert_eq!(set.threshold, "1000");
    assert_eq!(
        body(&only_request(&server).await),
        json!({ "payment_method_id": "pm_1", "threshold": 1000, "amount": 5000 })
    );

    let server = serve("GET", route, ok(auto_top_up())).await;
    client(&server).wallets().auto_top_up().retrieve("wal_1").await.unwrap();
    let server = serve("DELETE", route, ok(auto_top_up())).await;
    client(&server).wallets().auto_top_up().delete("wal_1").await.unwrap();
}

#[tokio::test]
async fn gift_codes_are_issued_listed_and_disabled() {
    let mut issued = gift_code();
    issued["code"] = json!("ABCD-EFGH-9XYZ");
    let server = serve("POST", "/v1/wallet-gift-codes", created(issued)).await;
    let params = CreateWalletGiftCodeParams::new(Currency::Try, 1000);
    assert_eq!(client(&server).wallet_gift_codes().create(params).await.unwrap().code, "ABCD-EFGH-9XYZ");
    assert_eq!(body(&only_request(&server).await), json!({ "currency": "TRY", "amount": 1000 }));

    let server = serve("GET", "/v1/wallet-gift-codes", page(vec![gift_code()])).await;
    client(&server).wallet_gift_codes().list(ListWalletGiftCodesParams::new()).await.unwrap();
    let server = serve("POST", "/v1/wallet-gift-codes/wgc_1/disable", ok(gift_code())).await;
    client(&server).wallet_gift_codes().disable("wgc_1", DisableWalletGiftCodeParams::new()).await.unwrap();
}

#[tokio::test]
async fn a_wallet_pays_for_and_receives_from_a_payment() {
    let mut paid = payment();
    paid["wallet_id"] = json!("wal_1");
    paid["wallet_amount"] = json!(500);
    let server = serve("POST", "/v1/payments/pmt_test_1/wallet", ok(paid)).await;
    let params = ApplyWalletPaymentParams::new("wal_1").amount(500);
    let applied = client(&server).payments().apply_wallet("pmt_test_1", params).await.unwrap();
    assert_eq!(applied.wallet_id.as_deref(), Some("wal_1"));
    assert_eq!(body(&only_request(&server).await), json!({ "wallet_id": "wal_1", "amount": 500 }));

    let server = serve("DELETE", "/v1/payments/pmt_test_1/wallet", ok(payment())).await;
    client(&server).payments().remove_wallet("pmt_test_1").await.unwrap();

    let server = serve("POST", "/v1/payments/pmt_test_1/refund", ok(payment())).await;
    let params =
        RefundPaymentParams::new().amount(500).refund_to(RefundPaymentParamsRefundTo::Wallet).wallet_id("wal_1");
    client(&server).payments().refund("pmt_test_1", params).await.unwrap();
    assert_eq!(
        body(&only_request(&server).await),
        json!({ "amount": 500, "refund_to": "wallet", "wallet_id": "wal_1" })
    );
}

#[tokio::test]
async fn the_payer_picks_an_attached_wallet() {
    let mut session = checkout_session();
    session["wallets"] = json!([{ "id": "wal_1", "name": null, "currency": "TRY", "available": 4000 }]);
    let server = serve("POST", "/v1/checkout-sessions/token/cst_test_abc/wallet", ok(session)).await;
    let params = UseCheckoutWalletParams::new(Some("wal_1".to_owned()));
    let session = public_client(&server).checkout_sessions().use_wallet("cst_test_abc", params).await.unwrap();
    assert_eq!(session.wallets.unwrap()[0].id, "wal_1");
    assert_eq!(body(&only_request(&server).await), json!({ "wallet_id": "wal_1" }));
}
