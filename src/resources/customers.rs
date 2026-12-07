//! Customers: the people and companies that payments, subscriptions and invoices belong to, with their billing and
//! shipping addresses.
//!
//! A customer's currency credit is reached with `customers().credits()` (module
//! [`customer_credits`](crate::customer_credits)) and its entitlements with `customers().entitlements()` (module
//! [`entitlements`](crate::entitlements)).

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Metadata, Page};

impl Client {
    /// Customers: `create`, `retrieve`, `list`, `update`, `delete`, plus `addresses()`, `credits()` and
    /// `entitlements()`.
    pub fn customers(&self) -> Customers<'_> {
        Customers { http: self.http() }
    }
}

/// The customers API. Get it with [`Client::customers`].
#[derive(Debug, Clone, Copy)]
pub struct Customers<'a> {
    pub(crate) http: &'a HttpClient,
}

impl<'a> Customers<'a> {
    /// The addresses of a customer.
    pub fn addresses(&self) -> CustomerAddresses<'a> {
        CustomerAddresses { http: self.http }
    }

    /// Creates a customer. `POST /v1/customers`
    ///
    /// `external_reference` must be unique per account among live customers; a taken one is refused with 409 and
    /// the error code `external_reference_taken`.
    pub fn create(&self, params: CreateCustomer) -> Call<Customer> {
        let request =
            Request::post(&["v1", "customers"]).query_param("account_id", params.account_id.as_deref()).json(&params);
        Call::data(self.http, request)
    }

    /// Returns one customer with its addresses. `GET /v1/customers/{id}`
    pub fn retrieve(&self, customer_id: &str) -> Call<Customer> {
        Call::data(self.http, Request::get(&["v1", "customers", customer_id]))
    }

    /// Returns one page of customers. `GET /v1/customers`
    pub fn list(&self, params: ListCustomers) -> Call<Page<Customer>> {
        Call::page(self.http, Request::get(&["v1", "customers"]).query(&params))
    }

    /// Changes the profile, contact fields and metadata of a customer. `PATCH /v1/customers/{id}`
    ///
    /// Structured addresses are changed through [`addresses()`](Self::addresses).
    pub fn update(&self, customer_id: &str, params: UpdateCustomer) -> Call<Customer> {
        Call::data(self.http, Request::patch(&["v1", "customers", customer_id]).json(&params))
    }

    /// Soft-deletes a customer. `DELETE /v1/customers/{id}`
    ///
    /// A customer that still has a subscription is refused with 409 and the error code
    /// `customer_has_active_subscriptions`: cancel the subscriptions first.
    pub fn delete(&self, customer_id: &str) -> Call<()> {
        Call::empty(self.http, Request::delete(&["v1", "customers", customer_id]))
    }
}

/// The addresses of a customer. Get it with [`Customers::addresses`].
#[derive(Debug, Clone, Copy)]
pub struct CustomerAddresses<'a> {
    http: &'a HttpClient,
}

impl CustomerAddresses<'_> {
    /// Adds an address to a customer. `POST /v1/customers/{id}/addresses`
    pub fn create(&self, customer_id: &str, params: CreateCustomerAddress) -> Call<CustomerAddress> {
        Call::data(self.http, Request::post(&["v1", "customers", customer_id, "addresses"]).json(&params))
    }

    /// Changes fields of an address. `PATCH /v1/customers/{id}/addresses/{address_id}`
    pub fn update(&self, customer_id: &str, address_id: &str, params: UpdateCustomerAddress) -> Call<CustomerAddress> {
        let request = Request::patch(&["v1", "customers", customer_id, "addresses", address_id]).json(&params);
        Call::data(self.http, request)
    }

    /// Makes the address the default of its type. `POST /v1/customers/{id}/addresses/{address_id}/mark-primary`
    pub fn mark_primary(&self, customer_id: &str, address_id: &str) -> Call<CustomerAddress> {
        let request =
            Request::post(&["v1", "customers", customer_id, "addresses", address_id, "mark-primary"]).json(&json!({}));
        Call::data(self.http, request)
    }

    /// Removes an address. `DELETE /v1/customers/{id}/addresses/{address_id}`
    pub fn delete(&self, customer_id: &str, address_id: &str) -> Call<()> {
        let request = Request::delete(&["v1", "customers", customer_id, "addresses", address_id]);
        Call::empty(self.http, request)
    }
}

string_enum! {
    /// What an address is used for.
    pub enum AddressType {
        /// Billing address.
        Billing = "BILLING",
        /// Shipping address.
        Shipping = "SHIPPING",
        /// Both billing and shipping.
        Both = "BOTH",
    }
}

/// A person or company that payments, subscriptions and invoices belong to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Customer {
    /// Customer id.
    pub id: String,
    /// Account the customer belongs to.
    pub account_id: String,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Email address.
    #[serde(default)]
    pub email: Option<String>,
    /// Phone number.
    #[serde(default)]
    pub phone: Option<String>,
    /// Country code.
    #[serde(default)]
    pub country: Option<String>,
    /// Your own id for this customer, unique per account among live customers.
    #[serde(default)]
    pub external_reference: Option<String>,
    /// Further email addresses.
    #[serde(default)]
    pub alternate_emails: Vec<String>,
    /// Whether this is a guest checkout identity rather than a saved customer.
    #[serde(default)]
    pub is_guest: bool,
    /// Your key-value data.
    #[serde(default)]
    pub metadata: Metadata,
    /// Whether the customer was deleted.
    #[serde(default)]
    pub deleted: bool,
    /// Billing and shipping addresses.
    #[serde(default)]
    pub addresses: Vec<CustomerAddress>,
    /// When the customer was created, ISO 8601.
    pub created_at: String,
    /// When the customer last changed, ISO 8601.
    pub updated_at: String,
}

/// A billing or shipping address of a customer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CustomerAddress {
    /// Address id.
    pub id: String,
    /// Customer the address belongs to.
    pub customer_id: String,
    /// What the address is used for.
    pub r#type: AddressType,
    /// Whether this is the default address of its type.
    #[serde(default)]
    pub is_default: bool,
    /// Your label for the address.
    #[serde(default)]
    pub label: Option<String>,
    /// Country code.
    pub country: String,
    /// City.
    #[serde(default)]
    pub city: Option<String>,
    /// State or province.
    #[serde(default)]
    pub state: Option<String>,
    /// First address line.
    #[serde(default)]
    pub line1: Option<String>,
    /// Second address line.
    #[serde(default)]
    pub line2: Option<String>,
    /// Postal code.
    #[serde(default)]
    pub zip: Option<String>,
    /// Whether the address was deleted.
    #[serde(default)]
    pub deleted: bool,
    /// When the address was deleted, ISO 8601.
    #[serde(default)]
    pub deleted_at: Option<String>,
    /// When the address was created, ISO 8601.
    pub created_at: String,
    /// When the address last changed, ISO 8601.
    pub updated_at: String,
}

params! {
    /// Parameters of `customers().create(..)`.
    pub struct CreateCustomer {
        required {
            /// Name of the person or company.
            name: String,
        }
        query {
            /// Account to attach the customer to. Defaults to the account of the API key.
            account_id: String,
        }
        /// Email address.
        email: String,
        /// Phone number.
        phone: String,
        /// Country code.
        country: String,
        /// Your own id for this customer, unique per account among live customers.
        external_reference: String,
        /// Further email addresses.
        alternate_emails: Vec<String>,
        /// Your key-value data.
        metadata: Metadata,
        /// Addresses to create with the customer.
        addresses: Vec<CustomerAddressInput>,
    }
}

params! {
    /// An address given with `customers().create(..)`.
    pub struct CustomerAddressInput {
        required {
            /// What the address is used for.
            r#type: AddressType,
            /// Country code.
            country: String,
        }
        /// Id to give the address.
        id: String,
        /// Whether this is the default address of its type. Defaults to `false`.
        is_default: bool,
        /// Your label for the address.
        label: String,
        /// City.
        city: String,
        /// State or province.
        state: String,
        /// First address line.
        line1: String,
        /// Second address line.
        line2: String,
        /// Postal code.
        zip: String,
    }
}

params! {
    /// Filters of `customers().list(..)`.
    pub struct ListCustomers {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only customers with this id of yours.
        external_reference: String,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `customers().update(..)`. Fields left unset keep their value.
    pub struct UpdateCustomer {
        /// Name.
        name: String,
        /// Email address.
        email: String,
        /// Phone number.
        phone: String,
        /// Country code.
        country: String,
        /// Your key-value data.
        metadata: Metadata,
    }
}

params! {
    /// Parameters of `customers().addresses().create(..)`.
    pub struct CreateCustomerAddress {
        required {
            /// What the address is used for.
            r#type: AddressType,
            /// Whether this is the default address of its type.
            is_default: bool,
            /// Country code.
            country: String,
        }
        /// Your label for the address.
        label: String,
        /// City.
        city: String,
        /// State or province.
        state: String,
        /// First address line.
        line1: String,
        /// Second address line.
        line2: String,
        /// Postal code.
        zip: String,
    }
}

params! {
    /// Parameters of `customers().addresses().update(..)`. Fields left unset keep their value.
    pub struct UpdateCustomerAddress {
        /// Your label for the address.
        label: String,
        /// Country code.
        country: String,
        /// City.
        city: String,
        /// State or province.
        state: String,
        /// First address line.
        line1: String,
        /// Second address line.
        line2: String,
        /// Postal code.
        zip: String,
    }
}
