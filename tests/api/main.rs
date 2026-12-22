//! Tests of the public API against a local mock server: one module per resource, plus `client` for the behavior
//! every call shares.

mod common;

mod account;
mod billing_settings;
mod charges;
mod checkout_sessions;
mod client;
mod customer_credits;
mod customers;
mod disputes;
mod entitlements;
mod features;
mod invoices;
mod meters;
mod payment_links;
mod payment_methods;
mod payment_provider_configs;
mod payment_providers;
mod payments;
mod prices;
mod product_features;
mod products;
mod readme;
mod refunds;
mod reports;
mod routing_plans;
mod routing_policy;
mod search;
mod subscriptions;
mod transactions;
mod wallets;
mod webhooks;
