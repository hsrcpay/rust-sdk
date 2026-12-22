# Changelog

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
