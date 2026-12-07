# HSRCPay Rust SDK

[![crates.io](https://img.shields.io/crates/v/hsrcpay.svg)](https://crates.io/crates/hsrcpay)
[![docs.rs](https://docs.rs/hsrcpay/badge.svg)](https://docs.rs/hsrcpay)
[![CI](https://github.com/hsrcpay/rust-sdk/actions/workflows/ci.yaml/badge.svg)](https://github.com/hsrcpay/rust-sdk/actions/workflows/ci.yaml)

The official Rust SDK for [HSRCPay](https://hsrcpay.com), the payment orchestration platform: payments, checkout,
subscriptions, invoices and webhooks with typed requests and responses, built-in retries and idempotency.

- Typed parameters and responses for the whole v1 API a secret key can call.
- One `Error` type, with the HTTP status, the API's error code and the request id.
- Safe automatic retries with backoff; `Retry-After` is honored.
- Async, on [reqwest](https://crates.io/crates/reqwest) and [tokio](https://crates.io/crates/tokio). No `unsafe`.

## Install

```sh
cargo add hsrcpay
```

Rust 1.85 or newer. TLS uses rustls by default; for the platform's TLS library:

```toml
hsrcpay = { version = "0.0", default-features = false, features = ["native-tls"] }
```

## Quick start

```rust
use hsrcpay::payments::{Card, ConfirmPayment, CreatePayment, PaymentMethodInput};
use hsrcpay::{Client, Currency};

#[tokio::main]
async fn main() -> Result<(), hsrcpay::Error> {
    let client = Client::new(std::env::var("HSRCPAY_API_KEY").unwrap_or_default())?;

    // 25.00 USD: amounts are integers in minor units.
    let payment = client.payments().create(CreatePayment::new().amount(2500).currency(Currency::Usd)).await?;

    let card = Card::new("Ada Lovelace", "4242424242424242", "12", "2030", "123");
    let confirmed = client
        .payments()
        .confirm(&payment.id, ConfirmPayment::new(PaymentMethodInput::card(card)))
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
| `PublicClient` | publishable, `pk_...` | a browser or app, through your code | read and confirm a payment, and the hosted checkout steps of a session token |

```rust
use std::time::Duration;

let client = hsrcpay::Client::builder("sk_test_...")
    .timeout(Duration::from_secs(20))
    .max_retries(3)
    .build()?;
```

## Resources

| Area | Accessors on `Client` |
| --- | --- |
| Payments | `payments()`, `charges()`, `refunds()`, `transactions()`, `disputes()` |
| Routing | `routing_plans()`, `routing_policy()`, `payment_providers()`, `payment_provider_configs()` |
| Customers | `customers()` with `addresses()`, `credits()`, `entitlements()`; `payment_methods()`, `entitlements()` |
| Catalog | `products()` with `prices()` and `features()`; `prices()`, `features()` |
| Checkout | `checkout_sessions()`, `payment_links()` |
| Billing | `subscriptions()`, `invoices()`, `billing_settings()`, `meters()`, `meter_events()` |
| Account | `account()`, `webhooks()`, `reports()`, `search()` |

Every method returns a `Call`. Await it, or adjust that one call first:

```rust
let payment = client.payments().retrieve("pmt_...").timeout(Duration::from_secs(5)).max_retries(0).await?;
```

Lists return a `Page<T>` with `data`, `total`, `page`, `limit`, `pages` and `has_next()`.

## Errors

```rust
use hsrcpay::ErrorKind;

match client.payments().retrieve("pmt_...").await {
    Ok(payment) => println!("{}", payment.status),
    Err(error) if error.kind() == ErrorKind::NotFound => println!("no such payment"),
    Err(error) if error.is_retryable() => println!("try again later: {error}"),
    Err(error) => {
        // The request id is what support asks for.
        eprintln!("{error} (request {:?}, code {:?})", error.request_id(), error.error_code());
    }
}
```

A declined card is not an error: `confirm` succeeds and `confirm_result.ok` is `false`.

## Retries and idempotency

A call that fails on the network, times out, or is answered with `429`, `502`, `503` or `504` is sent again with
exponential backoff (2 retries by default) when repeating it cannot have a second effect:

- every `GET`, `PUT` and `DELETE`, except saving a routing policy, which writes a new version each time;
- `payments().confirm(..)` when you give it an `.idempotency_key(..)`. The API honors the key on this endpoint
  only, so a repeated confirm never charges twice.

Every other `POST` and `PATCH` is sent once. When the API asks to wait longer than 8 seconds (`Retry-After`), the
call returns the error at once, with the wait in `ApiError::retry_after`.

## Webhooks

Verify a delivery on the exact bytes you received, before any JSON parsing:

```rust
use hsrcpay::webhooks::{SIGNATURE_HEADER, construct_event};

// `body` is the raw request body, `signature` the value of the `X-Hsrcpay-Signature` header.
let event = construct_event(body, signature, &webhook_secret)?;
if event.event == "payment.succeeded" {
    println!("payment {} succeeded", event.metadata.subject_id);
}
```

The scheme has no timestamp, so deduplicate on `event.id`.

## Compatibility

The API can add fields and enum values at any time. Response structs ignore fields they do not know and enums keep
an unknown value in an `Unknown` variant, so a running integration keeps working. Structs and enums are
`#[non_exhaustive]`: build parameters with `::new(..)` and the chained setters.

## Links

- Documentation: <https://hsrcpay.com/docs/sdk>
- API reference of the crate: <https://docs.rs/hsrcpay>
- Releases: [docs/releasing.md](docs/releasing.md)
- Help: [SUPPORT.md](SUPPORT.md), security reports: [SECURITY.md](SECURITY.md)

## License

[HSRCPAY API Client License](LICENSE).
