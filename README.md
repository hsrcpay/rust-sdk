# HSRCPay Rust SDK

[![crates.io](https://img.shields.io/crates/v/hsrcpay.svg)](https://crates.io/crates/hsrcpay)
[![docs.rs](https://docs.rs/hsrcpay/badge.svg)](https://docs.rs/hsrcpay)
[![CI](https://github.com/hsrcpay/rust-sdk/actions/workflows/ci.yaml/badge.svg)](https://github.com/hsrcpay/rust-sdk/actions/workflows/ci.yaml)

The official Rust SDK for [HSRCPay](https://hsrcpay.com), the payment orchestration platform: payments, checkout,
subscriptions, invoices and webhooks with typed requests and responses, built-in retries and idempotency.

- Typed parameters and responses for the whole v1 API a secret key can call.
- One `Error` type, with the HTTP status, the API's error type and code, and the request id.
- Safe automatic retries with backoff; every `POST` carries an idempotency key, so a retry is applied once.
- Async, on [reqwest](https://crates.io/crates/reqwest) and [tokio](https://crates.io/crates/tokio). No `unsafe`.

This crate targets HSRCPay API version **2026-12-19**, sent as the `Hsrcpay-Version` header on every request. It
follows [semantic versioning](https://semver.org); the API version is pinned per release, and moving to a newer API
version is a new major version of the crate.

## Install

```sh
cargo add hsrcpay
```

Rust 1.85 or newer. TLS uses rustls by default; for the platform's TLS library:

```toml
hsrcpay = { version = "2", default-features = false, features = ["native-tls"] }
```

Coming from 1.x? See [Upgrading from 1.x](#upgrading-from-1x).

## Quick start

```rust
use hsrcpay::payments::{
    ConfirmPaymentParams, ConfirmPaymentParamsPaymentMethod, ConfirmPaymentParamsPaymentMethod1,
    ConfirmPaymentParamsPaymentMethod1Data, ConfirmPaymentParamsPaymentMethod1Data1,
    ConfirmPaymentParamsPaymentMethod1Type, CreatePaymentParams,
};
use hsrcpay::{Client, Currency};

#[tokio::main]
async fn main() -> Result<(), hsrcpay::Error> {
    // Reads the key from HSRCPAY_API_KEY.
    let client = Client::from_env()?;

    // 25.00 USD: amounts are integers in minor units.
    let payment = client.payments().create(CreatePaymentParams::new().amount(2500).currency(Currency::Usd)).await?;

    let card = ConfirmPaymentParamsPaymentMethod1Data1::new("Ada Lovelace", "4242424242424242", "12", "2030").cvv("123");
    let method = ConfirmPaymentParamsPaymentMethod::ConfirmPaymentParamsPaymentMethod1(
        ConfirmPaymentParamsPaymentMethod1::new(
            ConfirmPaymentParamsPaymentMethod1Type::Card,
            ConfirmPaymentParamsPaymentMethod1Data::ConfirmPaymentParamsPaymentMethod1Data1(card),
        ),
    );
    let confirmed = client
        .payments()
        .confirm(&payment.id, ConfirmPaymentParams::new().payment_method(method))
        .idempotency_key(format!("confirm-{}", payment.id))
        .await?;

    println!("{} is {}", confirmed.payment.id, confirmed.payment.status);
    Ok(())
}
```

A key that contains `_test_` works in the sandbox; there is no separate environment option.

## Clients

| Client | Key | Where | What it can do |
| --- | --- | --- | --- |
| `Client` | secret, `sk_...` | your server | everything below |
| `PublicClient` | publishable, `pk_...` | a browser or app, through your code | read, prepare (from the account's registered card entry origins only), confirm, continue and list the methods of a payment; read a checkout session by its token, set its amount, pick a wallet and prepare it |

```rust
use std::time::Duration;

let client = hsrcpay::Client::builder("sk_test_...")
    .timeout(Duration::from_secs(20))
    .max_retries(3)
    .build()?;
```

A client is cheap to clone; every clone shares one connection pool.

## Resources

| Area | Accessors on `Client` |
| --- | --- |
| Payments | `payments()`, `charges()`, `refunds()`, `transactions()`, `disputes()` |
| Routing | `routing_plans()`, `routing_policy()` with `draft()`, `versions()` and `test_cases()`; `payment_providers()`, `payment_provider_configs()` with `fee_rules()` |
| Customers | `customers()` with `addresses()`, `pending_invoice_items()`, `credits()` and `entitlements()` (with `grants()` and `credit_ledger()`); `payment_methods()`; `entitlements()` |
| Wallets | `wallets()` with `transactions()`, `grants()`, `holds()` and `auto_top_up()`; `wallet_gift_codes()` |
| Catalog | `products()` with `prices()` and `features()`; `prices()`, `features()` |
| Checkout | `checkout_sessions()`, `payment_links()` |
| Billing | `subscriptions()` with `changes()`, `invoices()` with `lines()`, `billing_settings()`, `meters()`, `meter_events()` |
| Account | `account()` with `settings()`, `activity()` and `requirements()`; `webhooks()` with `deliveries()`; `reports()`, `search()` |

`PublicClient` has `payments()` and `checkout_sessions()`, with only the calls a publishable key may make.

`payments().lookup_card` takes the first 6 to 8 digits of a card number and returns the card facts and installment
counts. A full card number is refused before anything is sent.

`payments()` also has `prepare` (take the card once: card and risk facts, installment counts, a dry run of the route),
`preparations().retrieve` and `r#continue` (after the browser ran a `client_confirm` next action). Confirm takes
exactly one of `payment_method` and `preparation_id`. Raw card data needs the account capability
`payments.server_card_data`; from a publishable key it is accepted only on HSRCPay's own card entry pages and the
account's registered card entry origins (merchant form mode), so `PublicClient` has `prepare` but no
`preparations()`. The server-sent event streams (`GET /v1/payments/{id}/events`,
`GET /v1/checkout-sessions/token/{token}/events`) are not in the SDK.

Every method takes its parameters as a `...Params` struct: build it with `::new(..)` (required fields) and chained
setters. Every method returns a `Call`. Await it, or adjust that one call first:

```rust
use std::time::Duration;
use hsrcpay::payments::RetrievePaymentParams;

let payment = client
    .payments()
    .retrieve("pmt_...", RetrievePaymentParams::new().include_charges(true))
    .timeout(Duration::from_secs(5))
    .max_retries(0)
    .await?;
```

Lists return a `Page<T>` with `data`, `total`, `page`, `limit`, `pages` and `has_next()`; `.paginate()` walks every
page:

```rust
use hsrcpay::customers::ListCustomersParams;

let mut customers = client.customers().list(ListCustomersParams::new()).paginate();
while let Some(customer) = customers.next().await {
    println!("{}", customer?.id);
}
```

`.with_response()` also returns the HTTP status, the headers and the request id.

## Errors

```rust
use hsrcpay::ErrorKind;
use hsrcpay::payments::RetrievePaymentParams;

match client.payments().retrieve("pmt_...", RetrievePaymentParams::new()).await {
    Ok(payment) => println!("{}", payment.status),
    Err(error) if error.kind() == ErrorKind::NotFound => println!("no such payment"),
    Err(error) if error.is_retryable() => println!("try again later: {error}"),
    Err(error) => {
        // The request id is what support asks for.
        eprintln!("{error} (request {:?}, code {:?})", error.request_id(), error.error_code());
    }
}
```

An API error is `Error::Api(ApiError)` with `status`, `message`, `type`, `error_code`, `param` and `request_id`, read
from `{ "error": { "type", "code", "message", "param", "request_id" } }`. A declined card is not an error: `confirm`
succeeds and `confirm_result.ok` is `false`.

A value that breaks a text pattern of the API (an email, a card's expiry month) is an `Error::Validation`: nothing is
sent, and the message names the field but never the value.

## Retries and idempotency

A call that fails on the network, times out, or is answered with `429`, `502`, `503` or `504` is sent again with
exponential backoff (2 retries by default) when repeating it cannot have a second effect:

- every `GET`, `PUT` and `DELETE`, except saving the routing policy draft, which writes a new revision each time;
- every `POST`. The SDK sends an `Idempotency-Key` (`hsrc_` and a random UUID) with each `POST` and keeps the same key
  for every attempt, so the API applies the call once. Pass `.idempotency_key(..)` to use your own key, for example
  an order id, so that a repeat from your side is applied once too.

`PATCH` calls are sent once. When the API asks to wait longer than 8 seconds (`Retry-After`), the call returns the
error at once, with the wait in `ApiError::retry_after`.

A `409` with `idempotency_key_in_use` means that an earlier attempt is still running, so the SDK repeats the call with the
same key. If it is still running after the last retry, the call returns `Error::OutcomeUnknown`. For that error, a timeout
and a connection failure, `error.idempotency_key()` gives the key. The API may have applied such a call. Repeat it with
that key; a new key can charge twice.

Without a timeout of your own an attempt gets 30 seconds, and `payments().confirm`, `capture` and `refund` get 130.
`Error::Timeout` holds a `Timeout`, which reads as a `Duration`. Code from 3.0 that names its type as `Duration`, or builds
the variant, has to change.

## Webhooks

Verify a delivery on the exact bytes you received, before any JSON parsing:

```rust
use hsrcpay::webhooks::{WebhookEvent, construct_event};

// `body` is the raw request body, `signature` the value of the `Hsrcpay-Signature` header
// (or `X-Hsrcpay-Signature`), `None` when it is missing.
let event: WebhookEvent = construct_event(body, signature, &[webhook_secret], None)?;
println!("event {}: {}", event.id, event.data);
```

`t=<unix>,v1=<hex>` signatures are accepted up to 5 minutes old (pass a `Duration` to change that); the older
`sha256=<hex>` form is accepted too. Pass several secrets while you rotate one. Deduplicate on `event.id`: it stays the
same when a delivery is retried. `WebhookEvent<T>` parses `data` into your own type.

## Compatibility

The API can add fields and enum values at any time. Response structs ignore fields they do not know and enums keep
an unknown value in an `Unknown` variant, so a running integration keeps working. Structs and enums are
`#[non_exhaustive]`: build parameters with `::new(..)` and the chained setters.

## Upgrading from 1.x

| 1.x | 2.0 |
| --- | --- |
| `UpdateCustomerParams` has `address`, `city`, `state`, `zip` | removed; use `customers().addresses()` |
| `UpdateCustomerParams::name`, `phone`, `country` take text | take `Option<String>`; `None` clears the field |
| `amount`, `unit_amount` and `max_amount` of checkout amounts, customer credits, pending invoice items and invoice lines take any JSON value | integers in minor units |
| `fixed_amount`, `customer_input_min`, `customer_input_max` and `customer_input_preset` of payment links take any JSON value | text of digits, `"2900"`; on update, `customer_input_min` and `customer_input_max` take `Option<String>` and `None` removes the limit |
| `period_start`, `period_end` of invoice lines and `billing_cycle_anchor` take any JSON value | `Option<String>`, an ISO 8601 instant |
| `include_stats("true")`, `include_archived("true")` | `include_stats(true)`, `include_archived(true)` |
| `guest("true")`, `has_active_subscription("true")` | still compile; the fields are now `payment_providers::BooleanText` |
| `RetrievePaymentProviderParamsSandboxMode` | `BooleanText` |
| `account().update(..)` returns `Account` | returns `AccountUpdateResult`, without the requirement fields |
| `preferences.card` of a confirmation is `CreatePaymentParamsPreferencesCard` | `ConfirmPaymentParamsPreferencesCard` |
| a flag set to `false` is left out of the query | it is sent as `false` |
| patterns are checked by the API | checked before sending, `Error::Validation` |

## Links

- Documentation: <https://hsrcpay.com/docs/sdk>
- API reference of the crate: <https://docs.rs/hsrcpay>
- Releases: [docs/releasing.md](docs/releasing.md)
- Help: [SUPPORT.md](SUPPORT.md), security reports: [SECURITY.md](SECURITY.md)

## License

[HSRCPAY API Client License](LICENSE).
