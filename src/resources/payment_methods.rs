//! Payment methods: saved cards, wallets, bank methods and crypto addresses of an account's customers.
//!
//! A card method is saved when a payer confirms a payment with card data and `save: true`. Wallet and crypto
//! methods can also be created ahead of time with `payment_methods().create(..)`. Responses hold tokenized metadata
//! only, never a card number or CVV.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Metadata, Page};

impl Client {
    /// Payment methods: `list`, `retrieve`, `create`, `attach`, `detach` and `delete`.
    pub fn payment_methods(&self) -> PaymentMethods<'_> {
        PaymentMethods { http: self.http() }
    }
}

/// The payment methods API. Get it with [`Client::payment_methods`].
#[derive(Debug, Clone, Copy)]
pub struct PaymentMethods<'a> {
    http: &'a HttpClient,
}

impl PaymentMethods<'_> {
    /// Returns one page of payment methods. `GET /v1/payment-methods`
    pub fn list(&self, params: ListPaymentMethods) -> Call<Page<PaymentMethod>> {
        Call::page(self.http, Request::get(&["v1", "payment-methods"]).query(&params))
    }

    /// Returns one payment method. `GET /v1/payment-methods/{id}`
    pub fn retrieve(&self, payment_method_id: &str) -> Call<PaymentMethod> {
        Call::data(self.http, Request::get(&["v1", "payment-methods", payment_method_id]))
    }

    /// Creates a wallet or crypto payment method. `POST /v1/payment-methods`
    ///
    /// ```no_run
    /// # async fn run(client: hsrcpay::Client) -> Result<(), hsrcpay::Error> {
    /// use hsrcpay::payment_methods::{CreateCryptoPaymentMethod, CreateWalletPaymentMethod, WalletBrand};
    ///
    /// let wallet = CreateWalletPaymentMethod::new(WalletBrand::CashAppPay).cashtag("$ada");
    /// client.payment_methods().create(wallet).await?;
    ///
    /// let crypto = CreateCryptoPaymentMethod::new("usdc", "solana").customer_id("cus_test_1");
    /// client.payment_methods().create(crypto).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn create(&self, params: impl Into<CreatePaymentMethod>) -> Call<PaymentMethod> {
        let request = Request::post(&["v1", "payment-methods"]).json(&params.into());
        Call::data(self.http, request)
    }

    /// Attaches a payment method to a customer. `POST /v1/payment-methods/{id}/attach`
    ///
    /// The method must be active and not a guest method; the customer must not be a guest and must belong to the
    /// same account.
    pub fn attach(&self, payment_method_id: &str, params: AttachPaymentMethod) -> Call<PaymentMethod> {
        let request = Request::post(&["v1", "payment-methods", payment_method_id, "attach"]).json(&params);
        Call::data(self.http, request)
    }

    /// Takes a payment method off its customer. `POST /v1/payment-methods/{id}/detach`
    pub fn detach(&self, payment_method_id: &str) -> Call<PaymentMethod> {
        let request = Request::post(&["v1", "payment-methods", payment_method_id, "detach"]).json(&json!({}));
        Call::data(self.http, request)
    }

    /// Detaches a payment method from its customer and removes it. `DELETE /v1/payment-methods/{id}`
    pub fn delete(&self, payment_method_id: &str) -> Call<()> {
        Call::empty(self.http, Request::delete(&["v1", "payment-methods", payment_method_id]))
    }
}

string_enum! {
    /// Kind of payment method.
    pub enum MethodKind {
        /// A card.
        Card = "card",
        /// A wallet such as Cash App Pay or Papara.
        Wallet = "wallet",
        /// A bank debit such as SEPA or ACH.
        BankDebit = "bank_debit",
        /// A bank transfer.
        BankTransfer = "bank_transfer",
        /// A crypto asset on one network.
        Crypto = "crypto",
    }
}

string_enum! {
    /// Whether a payment method can be used.
    pub enum PaymentMethodStatus {
        /// Can be used.
        Active = "ACTIVE",
        /// Can no longer be used.
        Inactive = "INACTIVE",
    }
}

string_enum! {
    /// A card network, in lowercase.
    pub enum CardNetwork {
        /// Visa.
        Visa = "visa",
        /// Mastercard.
        Mastercard = "mastercard",
        /// Troy.
        Troy = "troy",
        /// American Express.
        Amex = "amex",
        /// Discover.
        Discover = "discover",
        /// Maestro.
        Maestro = "maestro",
        /// UnionPay.
        Unionpay = "unionpay",
        /// Diners Club.
        Diners = "diners",
        /// JCB.
        Jcb = "jcb",
    }
}

string_enum! {
    /// How a card is funded.
    pub enum CardFunding {
        /// Credit card.
        Credit = "credit",
        /// Debit card.
        Debit = "debit",
        /// Prepaid card.
        Prepaid = "prepaid",
    }
}

string_enum! {
    /// A wallet brand.
    pub enum WalletBrand {
        /// Cash App Pay.
        CashAppPay = "cash_app_pay",
        /// Papara.
        Papara = "papara",
        /// PayPal.
        Paypal = "paypal",
    }
}

string_enum! {
    /// A bank debit scheme.
    pub enum BankDebitScheme {
        /// SEPA Direct Debit.
        Sepa = "sepa",
        /// ACH debit.
        Ach = "ach",
    }
}

string_enum! {
    /// A bank transfer rail.
    pub enum BankTransferRail {
        /// EFT.
        Eft = "eft",
        /// FAST.
        Fast = "fast",
        /// SWIFT.
        Swift = "swift",
    }
}

/// A saved payment method. Holds tokenized metadata only, never a card number or CVV.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentMethod {
    /// Payment method id.
    pub id: String,
    /// Account the method belongs to.
    pub account_id: String,
    /// Customer the method is attached to.
    #[serde(default)]
    pub customer_id: Option<String>,
    /// Kind of method. It decides the shape of `details`.
    pub kind: MethodKind,
    /// Stable method key, for example `card:visa`, `wallet:cash_app_pay` or `crypto:usdc@solana`.
    pub method_key: String,
    /// Brand to show, for example `visa`, `cash_app_pay` or `usdc`.
    #[serde(default)]
    pub display_brand: Option<String>,
    /// Suffix to show: the last 4 digits of a card, the end of a masked handle or of an address.
    #[serde(default)]
    pub display_suffix: Option<String>,
    /// Whether the method can be used.
    pub status: PaymentMethodStatus,
    /// Whether this is a guest method that cannot be attached to a customer.
    #[serde(default)]
    pub is_guest: bool,
    /// Country code.
    #[serde(default)]
    pub country: Option<String>,
    /// Kind specific fields, never secrets. Read them typed with [`PaymentMethod::typed_details`].
    #[serde(default)]
    pub details: Value,
    /// Result of the last attempt to save the method for the customer.
    #[serde(default)]
    pub save_preference: Option<PaymentMethodSavePreference>,
    /// Fingerprint that identifies the same card or account across methods.
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// Second fingerprint, computed another way.
    #[serde(default)]
    pub second_fingerprint: Option<String>,
    /// Your key-value data.
    #[serde(default)]
    pub metadata: Metadata,
    /// Whether the method was deleted.
    #[serde(default)]
    pub deleted: bool,
    /// When the method was created, ISO 8601.
    pub created_at: String,
    /// When the method last changed, ISO 8601.
    pub updated_at: String,
}

impl PaymentMethod {
    /// `details` read with the shape of `kind`. A kind or shape this version of the SDK does not know comes back
    /// as [`PaymentMethodDetails::Other`].
    pub fn typed_details(&self) -> PaymentMethodDetails {
        fn read<T: serde::de::DeserializeOwned>(details: &Value) -> Option<T> {
            serde_json::from_value(details.clone()).ok()
        }
        let typed = match self.kind {
            MethodKind::Card => read(&self.details).map(PaymentMethodDetails::Card),
            MethodKind::Wallet => read(&self.details).map(PaymentMethodDetails::Wallet),
            MethodKind::BankDebit => read(&self.details).map(PaymentMethodDetails::BankDebit),
            MethodKind::BankTransfer => read(&self.details).map(PaymentMethodDetails::BankTransfer),
            MethodKind::Crypto => read(&self.details).map(PaymentMethodDetails::Crypto),
            MethodKind::Unknown(_) => None,
        };
        typed.unwrap_or_else(|| PaymentMethodDetails::Other(self.details.clone()))
    }
}

/// The kind specific fields of a payment method. See [`PaymentMethod::typed_details`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PaymentMethodDetails {
    /// A card.
    Card(CardDetails),
    /// A wallet.
    Wallet(WalletDetails),
    /// A bank debit.
    BankDebit(BankDebitDetails),
    /// A bank transfer.
    BankTransfer(BankTransferDetails),
    /// A crypto asset on one network.
    Crypto(CryptoDetails),
    /// A kind or shape this version of the SDK does not know yet.
    Other(Value),
}

/// Fields of a card method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardDetails {
    /// Printed brand. `None` while a provider-hosted card page has not reported it.
    #[serde(default)]
    pub brand: Option<CardNetwork>,
    /// Every network that can process the card, printed brand first.
    #[serde(default)]
    pub acceptance_networks: Vec<CardNetwork>,
    /// How the card is funded.
    #[serde(default)]
    pub funding: Option<CardFunding>,
    /// Issuing bank.
    #[serde(default)]
    pub issuer: Option<String>,
    /// First digits of the card number (issuer identification number).
    #[serde(default)]
    pub iin: Option<i64>,
    /// Expiry month, 1 to 12.
    #[serde(default)]
    pub exp_month: Option<i64>,
    /// Expiry year.
    #[serde(default)]
    pub exp_year: Option<i64>,
    /// Masked name of the card holder.
    #[serde(default)]
    pub holder_name_masked: Option<String>,
}

/// Fields of a wallet method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WalletDetails {
    /// Wallet brand.
    pub brand: WalletBrand,
    /// Masked handle, for example a masked cashtag.
    #[serde(default)]
    pub masked_handle: Option<String>,
}

/// Fields of a bank debit method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BankDebitDetails {
    /// Debit scheme.
    pub scheme: BankDebitScheme,
    /// Name of the bank.
    #[serde(default)]
    pub bank_name: Option<String>,
    /// Masked name of the account holder.
    #[serde(default)]
    pub account_holder_masked: Option<String>,
    /// Mandate reference at the provider, when the scheme uses one.
    #[serde(default)]
    pub mandate_reference: Option<String>,
}

/// Fields of a bank transfer method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BankTransferDetails {
    /// Transfer rail.
    pub rail: BankTransferRail,
    /// Name of the bank.
    #[serde(default)]
    pub bank_name: Option<String>,
    /// Masked name of the account holder.
    #[serde(default)]
    pub account_holder_masked: Option<String>,
}

/// Fields of a crypto method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CryptoDetails {
    /// Asset, for example `usdc`.
    pub asset: String,
    /// Network, for example `solana`.
    pub network: String,
    /// Address the customer pays from, when known.
    #[serde(default)]
    pub payer_address: Option<String>,
    /// Where an overpay return or a refund goes.
    #[serde(default)]
    pub refund_address: Option<String>,
}

/// Result of the last attempt to save a method for the customer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentMethodSavePreference {
    /// Whether saving was asked for.
    #[serde(default)]
    pub requested: Option<bool>,
    /// Whether the method was saved.
    #[serde(default)]
    pub affected: Option<bool>,
    /// Whether saving is planned for later.
    #[serde(default)]
    pub planned: Option<bool>,
    /// Whether saving failed.
    #[serde(default)]
    pub failed: Option<bool>,
    /// Why saving failed.
    #[serde(default)]
    pub error: Option<String>,
}

params! {
    /// Filters of `payment_methods().list(..)`.
    pub struct ListPaymentMethods {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only methods attached to this customer.
        customer_id: String,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `payment_methods().attach(..)`.
    pub struct AttachPaymentMethod {
        required {
            /// Customer to attach the method to.
            customer_id: String,
        }
    }
}

/// Parameters of `payment_methods().create(..)`: a wallet or a crypto method.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CreatePaymentMethod {
    /// A wallet such as Cash App Pay or Papara.
    Wallet(CreateWalletPaymentMethod),
    /// A crypto asset on one network.
    Crypto(CreateCryptoPaymentMethod),
}

impl From<CreateWalletPaymentMethod> for CreatePaymentMethod {
    fn from(params: CreateWalletPaymentMethod) -> Self {
        CreatePaymentMethod::Wallet(params)
    }
}

impl From<CreateCryptoPaymentMethod> for CreatePaymentMethod {
    fn from(params: CreateCryptoPaymentMethod) -> Self {
        CreatePaymentMethod::Crypto(params)
    }
}

/// A wallet method to create. Sent with `kind: "wallet"`.
///
/// `Debug` masks the handle and the cashtag: they identify the customer's wallet account.
#[derive(Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CreateWalletPaymentMethod {
    /// Wallet brand.
    pub brand: WalletBrand,
    /// Account to create the method in. Defaults to the account of the API key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// Customer that owns the method.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_id: Option<String>,
    /// Your key-value data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    /// The customer's account at the wallet in the brand's own form (cashtag, Papara number, account email).
    /// Stored masked only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    /// Cash App's name for its handle. Stored masked only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cashtag: Option<String>,
}

impl CreateWalletPaymentMethod {
    /// Starts from the brand, with every optional field unset.
    pub fn new(brand: impl Into<WalletBrand>) -> Self {
        CreateWalletPaymentMethod {
            brand: brand.into(),
            account_id: None,
            customer_id: None,
            metadata: None,
            handle: None,
            cashtag: None,
        }
    }

    /// Account to create the method in. Defaults to the account of the API key.
    pub fn account_id(mut self, value: impl Into<String>) -> Self {
        self.account_id = Some(value.into());
        self
    }

    /// Customer that owns the method.
    pub fn customer_id(mut self, value: impl Into<String>) -> Self {
        self.customer_id = Some(value.into());
        self
    }

    /// Your key-value data.
    pub fn metadata(mut self, value: impl Into<Metadata>) -> Self {
        self.metadata = Some(value.into());
        self
    }

    /// The customer's account at the wallet. Stored masked only.
    pub fn handle(mut self, value: impl Into<String>) -> Self {
        self.handle = Some(value.into());
        self
    }

    /// Cash App's name for its handle. Stored masked only.
    pub fn cashtag(mut self, value: impl Into<String>) -> Self {
        self.cashtag = Some(value.into());
        self
    }
}

impl fmt::Debug for CreateWalletPaymentMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mask = |value: &Option<String>| value.as_ref().map(|_| "***");
        f.debug_struct("CreateWalletPaymentMethod")
            .field("brand", &self.brand)
            .field("account_id", &self.account_id)
            .field("customer_id", &self.customer_id)
            .field("metadata", &self.metadata)
            .field("handle", &mask(&self.handle))
            .field("cashtag", &mask(&self.cashtag))
            .finish()
    }
}

params! {
    /// A crypto method to create. Sent with `kind: "crypto"`.
    pub struct CreateCryptoPaymentMethod {
        required {
            /// Asset, for example `usdc`.
            asset: String,
            /// Network, for example `solana`.
            network: String,
        }
        /// Account to create the method in. Defaults to the account of the API key.
        account_id: String,
        /// Customer that owns the method.
        customer_id: String,
        /// Your key-value data.
        metadata: Metadata,
        /// Address the customer pays from, when known.
        payer_address: String,
        /// Where an overpay return or a refund goes.
        refund_address: String,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallet_debug_masks_the_handle_and_the_cashtag() {
        let params = CreateWalletPaymentMethod::new(WalletBrand::CashAppPay)
            .handle("$ada-secret-handle")
            .cashtag("$adacash")
            .customer_id("cus_1");
        let shown = format!("{params:?}");
        assert!(!shown.contains("ada-secret-handle"), "{shown}");
        assert!(!shown.contains("adacash"), "{shown}");
        assert!(shown.contains("***"), "{shown}");
        assert!(shown.contains("cus_1"), "{shown}");

        let plain = format!("{:?}", CreateWalletPaymentMethod::new(WalletBrand::Papara));
        assert!(plain.contains("handle: None"), "{plain}");

        let wrapped = format!("{:?}", CreatePaymentMethod::from(params));
        assert!(!wrapped.contains("ada-secret-handle"), "{wrapped}");
    }

    #[test]
    fn create_bodies_carry_the_kind() {
        let wallet = CreatePaymentMethod::from(CreateWalletPaymentMethod::new(WalletBrand::CashAppPay).cashtag("$ada"));
        assert_eq!(
            serde_json::to_value(&wallet).unwrap(),
            json!({ "kind": "wallet", "brand": "cash_app_pay", "cashtag": "$ada" })
        );
        let crypto = CreatePaymentMethod::from(CreateCryptoPaymentMethod::new("usdc", "solana"));
        assert_eq!(
            serde_json::to_value(&crypto).unwrap(),
            json!({ "kind": "crypto", "asset": "usdc", "network": "solana" })
        );
    }
}
