# Changelog

## [3.1.0](https://github.com/hsrcpay/rust-sdk/compare/v3.0.0...v3.1.0) (2026-12-30)


### Features

* unknown outcomes, longer payment timeouts and the current API ([#23](https://github.com/hsrcpay/rust-sdk/issues/23)) ([40392d7](https://github.com/hsrcpay/rust-sdk/commit/40392d7f66e455a8ac5eed07786d373704d4cdb2))


### Documentation

* code that names the type of Error::Timeout as Duration has to use Timeout, which reads as a Duration ([40392d7](https://github.com/hsrcpay/rust-sdk/commit/40392d7f66e455a8ac5eed07786d373704d4cdb2))

## [3.0.0](https://github.com/hsrcpay/rust-sdk/compare/v2.0.0...v3.0.0) (2026-12-28)


### ⚠ BREAKING CHANGES

* the actor type of a connector is CONNECTOR ([#18](https://github.com/hsrcpay/rust-sdk/issues/18))

### Features

* the actor type of a connector is CONNECTOR ([#18](https://github.com/hsrcpay/rust-sdk/issues/18)) ([5878d67](https://github.com/hsrcpay/rust-sdk/commit/5878d6752317871019b2000e936e1d5bfb03db31))

## [2.0.0](https://github.com/hsrcpay/rust-sdk/compare/v1.1.0...v2.0.0) (2026-12-26)


### ⚠ BREAKING CHANGES

* the parameters follow the API, see "Upgrading from 1.x" in the README.
    - UpdateCustomerParams has no address, city, state and zip any more. Use the customer addresses calls.
    - UpdateCustomerParams name, phone and country take an Option. None clears the field.
    - Amounts of checkout sessions, customer credits, pending invoice items and invoice lines are integers.
    - Payment link amounts are text of digits. On update, customer_input_min and customer_input_max take an Option.
    - Invoice line periods and billing_cycle_anchor are ISO 8601 text.
    - include_stats and include_archived are bool. guest and has_active_subscription are BooleanText.
    - RetrievePaymentProviderParamsSandboxMode is now BooleanText.
    - Updating an account returns AccountUpdateResult. The card preferences of a confirmation have their own type.
    - A query flag set to false is sent. It was left out before.
    - A value that breaks a text pattern of the API is refused with Error::Validation before anything is sent.

### Features

* account requirements, card lookup, typed amounts and patterns checked before sending ([#16](https://github.com/hsrcpay/rust-sdk/issues/16)) ([cd7a787](https://github.com/hsrcpay/rust-sdk/commit/cd7a787b0fb15a29b582bde248debaee84f554dc))
* regenerate from the HSRCPay API 2026-12-19 ([#14](https://github.com/hsrcpay/rust-sdk/issues/14)) ([18f45fe](https://github.com/hsrcpay/rust-sdk/commit/18f45fe6fec9b6be885e7e2b322344a3ef1569c8))

## [1.1.0](https://github.com/hsrcpay/rust-sdk/compare/v1.0.0...v1.1.0) (2026-12-22)


### ⚠ BREAKING CHANGES

* PaymentMethod and TransactionPaymentMethod drop is_guest, save_preference (PaymentMethodSavePreference) and second_fingerprint; they carry usage (TransactionPaymentMethodUsage), and PaymentMethod also saved_from_id and consumed_at. TransactionPaymentMethod drops fingerprint. TransactionPaymentMethodStatus gains Consumed.
* ConfirmPaymentParams::new() takes no argument; set the method with .payment_method(..) or a preparation with .preparation_id(..). PaymentProviderConfigFeeRuleCardOrigin moved from hsrcpay::payment_provider_configs to hsrcpay::payments.

### Features

* account branding and checkout configuration, regenerated with sdkgen 0.1.1 ([5160ac3](https://github.com/hsrcpay/rust-sdk/commit/5160ac3edd44055f097a6879dac06320be45abad))
* customer wallets, partial refunds and refunds to a wallet ([#13](https://github.com/hsrcpay/rust-sdk/issues/13)) ([3207412](https://github.com/hsrcpay/rust-sdk/commit/3207412b92ebaaf8c49c48085a40eeb41e4a1956))
* payments prepare, preparations().retrieve and continue, client_confirm next action and the provider catalog browser field (regenerated with sdkgen 0.1.1) ([01353e6](https://github.com/hsrcpay/rust-sdk/commit/01353e69b1031f888976e297adee573ad0922ed4))
* PublicClient payments().prepare for card entry origins, preparation risk entry and entry_origin, payment method usage (regenerated with sdkgen 0.1.1) ([9c8cb06](https://github.com/hsrcpay/rust-sdk/commit/9c8cb06dc5977945bed8a622457799c2c6e505b7))


### Documentation

* PublicClient prepare in the README ([10e1fe0](https://github.com/hsrcpay/rust-sdk/commit/10e1fe0b566aa8bf0acd2dcc14fd312dce5205e9))

## [1.0.0](https://github.com/hsrcpay/rust-sdk/compare/v0.1.0...v1.0.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* the SDK follows the 2026-12-19 API contract and sends Hsrcpay-Version: 2026-12-19.

### Features

* generate the SDK with sdkgen for HSRCPay API 2026-12-19 ([#4](https://github.com/hsrcpay/rust-sdk/issues/4)) ([7d640a8](https://github.com/hsrcpay/rust-sdk/commit/7d640a83225ab7c5d7ac314dfcee2e2516167475))
