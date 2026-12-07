//! Meters and usage events: a meter turns raw usage events into usage per customer.
//!
//! Meters are deactivated, never deleted. Events are sent with `client.meter_events().ingest(..)`.

use serde::{Deserialize, Serialize, Serializer};

use crate::http::{Call, HttpClient, Request};
use crate::{Client, Metadata, Page};

impl Client {
    /// Meters: `create`, `list`, `retrieve`, `update`, `deactivate`, `reactivate` and `event_summaries`.
    pub fn meters(&self) -> Meters<'_> {
        Meters { http: self.http() }
    }

    /// Usage events: `ingest`.
    pub fn meter_events(&self) -> MeterEvents<'_> {
        MeterEvents { http: self.http() }
    }
}

/// The meters API. Get it with [`Client::meters`].
#[derive(Debug, Clone, Copy)]
pub struct Meters<'a> {
    http: &'a HttpClient,
}

impl Meters<'_> {
    /// Creates a meter. `POST /v1/billing/meters`
    ///
    /// `event_name` is unique per account (409 with the error code `event_name_taken`). `event_name`,
    /// `aggregation`, `value_key` and `customer_key` are fixed after creation.
    pub fn create(&self, params: CreateMeter) -> Call<Meter> {
        let request = Request::post(&["v1", "billing", "meters"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Returns one page of meters, optionally filtered by status. `GET /v1/billing/meters`
    pub fn list(&self, params: ListMeters) -> Call<Page<Meter>> {
        Call::page(self.http, Request::get(&["v1", "billing", "meters"]).query(&params))
    }

    /// Returns one meter. A meter of another account answers 404. `GET /v1/billing/meters/{id}`
    pub fn retrieve(&self, meter_id: &str) -> Call<Meter> {
        self.retrieve_with(meter_id, MeterScope::new())
    }

    /// Returns one meter of the given account. `GET /v1/billing/meters/{id}`
    pub fn retrieve_with(&self, meter_id: &str, params: MeterScope) -> Call<Meter> {
        Call::data(self.http, Request::get(&["v1", "billing", "meters", meter_id]).query(&params))
    }

    /// Changes `display_name` or `status`. `PATCH /v1/billing/meters/{id}`
    ///
    /// `event_name`, `aggregation`, `value_key` and `customer_key` are fixed: the stored value is a no-op, a
    /// different value answers 400 with the error code `immutable_field` and the field in `details.field`.
    pub fn update(&self, meter_id: &str, params: UpdateMeter) -> Call<Meter> {
        let request = Request::patch(&["v1", "billing", "meters", meter_id])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params);
        Call::data(self.http, request)
    }

    /// Stops the meter from accepting new events; its data stays. `POST /v1/billing/meters/{id}/deactivate`
    pub fn deactivate(&self, meter_id: &str) -> Call<Meter> {
        self.deactivate_with(meter_id, MeterScope::new())
    }

    /// Deactivates a meter of the given account. `POST /v1/billing/meters/{id}/deactivate`
    pub fn deactivate_with(&self, meter_id: &str, params: MeterScope) -> Call<Meter> {
        Call::data(self.http, Request::post(&["v1", "billing", "meters", meter_id, "deactivate"]).query(&params))
    }

    /// Lets the meter accept events again. `POST /v1/billing/meters/{id}/reactivate`
    pub fn reactivate(&self, meter_id: &str) -> Call<Meter> {
        self.reactivate_with(meter_id, MeterScope::new())
    }

    /// Reactivates a meter of the given account. `POST /v1/billing/meters/{id}/reactivate`
    pub fn reactivate_with(&self, meter_id: &str, params: MeterScope) -> Call<Meter> {
        Call::data(self.http, Request::post(&["v1", "billing", "meters", meter_id, "reactivate"]).query(&params))
    }

    /// Returns the usage of one customer on the meter per UTC hour or UTC day, as a plain list.
    /// `GET /v1/billing/meters/{id}/event-summaries`
    ///
    /// Built from processed events; windows without data are left out. A range that yields more than 1000
    /// windows is refused.
    pub fn event_summaries(&self, meter_id: &str, params: ListMeterEventSummaries) -> Call<Vec<MeterEventSummary>> {
        Call::data(self.http, Request::get(&["v1", "billing", "meters", meter_id, "event-summaries"]).query(&params))
    }
}

/// The usage events API. Get it with [`Client::meter_events`].
#[derive(Debug, Clone, Copy)]
pub struct MeterEvents<'a> {
    http: &'a HttpClient,
}

impl MeterEvents<'_> {
    /// Sends one usage event or a batch of up to 500, and returns one result per event in request order.
    /// `POST /v1/billing/meter-events`
    ///
    /// Each result is `accepted`, `duplicate` (an event with the same `identifier` is already stored) or
    /// `invalid` (not stored). An invalid event does not fail a batch; a single event that is invalid fails the
    /// call with a 400 error that carries its code. The request is not retried: set `identifier` on every event
    /// so a resent event is not counted twice.
    pub fn ingest(&self, params: IngestMeterEvents) -> Call<Vec<MeterEventIngestResult>> {
        let request = Request::post(&["v1", "billing", "meter-events"])
            .query_param("account_id", params.account_id.as_deref())
            .json(&params.events);
        Call::data(self.http, request)
    }
}

string_enum! {
    /// How a meter turns the events of one customer into a usage value.
    pub enum MeterAggregation {
        /// Sum of the values.
        Sum = "sum",
        /// Number of events.
        Count = "count",
        /// The latest value.
        Last = "last",
        /// The highest value.
        Max = "max",
    }
}

string_enum! {
    /// Status of a meter.
    pub enum MeterStatus {
        /// Accepts events.
        Active = "active",
        /// Does not accept new events.
        Inactive = "inactive",
    }
}

string_enum! {
    /// Size of the windows of event summaries. Windows are aligned to UTC hours or UTC days.
    pub enum MeterValueGroupingWindow {
        /// One UTC hour.
        Hour = "hour",
        /// One UTC day.
        Day = "day",
    }
}

string_enum! {
    /// Result of one ingested event.
    pub enum MeterEventIngestStatus {
        /// Stored and queued for processing.
        Accepted = "accepted",
        /// An event with the same `identifier` is already stored; not counted again.
        Duplicate = "duplicate",
        /// Not stored; see `error`.
        Invalid = "invalid",
    }
}

/// A meter: turns usage events into usage per customer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Meter {
    /// Meter id.
    pub id: String,
    /// Account the meter belongs to.
    pub account_id: String,
    /// Name of the events the meter counts. Unique per account; fixed.
    pub event_name: String,
    /// Name shown in the dashboard.
    pub display_name: String,
    /// How values are aggregated; fixed.
    pub aggregation: MeterAggregation,
    /// Payload key that holds the value; fixed.
    pub value_key: String,
    /// Payload key that holds the customer id; fixed.
    pub customer_key: String,
    /// Status of the meter.
    pub status: MeterStatus,
    /// When the meter was created, ISO 8601.
    pub created_at: String,
    /// When the meter last changed, ISO 8601.
    pub updated_at: String,
}

/// Usage of one customer in one window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeterEventSummary {
    /// Start of the window, ISO 8601.
    pub window_start: String,
    /// End of the window, ISO 8601.
    pub window_end: String,
    /// Usage in the meter's aggregation, as a decimal string.
    pub value: String,
}

/// Result of one event of `meter_events().ingest(..)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeterEventIngestResult {
    /// Position of the event in the request, starting at 0.
    pub index: u32,
    /// Id of the stored event; `None` for an invalid event.
    #[serde(default)]
    pub id: Option<String>,
    /// What happened to the event.
    pub status: MeterEventIngestStatus,
    /// Why the event is invalid.
    #[serde(default)]
    pub error: Option<MeterEventIngestError>,
}

/// Why an ingested event is invalid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeterEventIngestError {
    /// Machine-readable code, for example `invalid_event`.
    pub code: String,
    /// What is wrong.
    pub message: String,
}

params! {
    /// Parameters of `meters().create(..)`.
    pub struct CreateMeter {
        required {
            /// Name of the events to count: lowercase letters, digits, `_`, `.` or `-`, starting with a letter
            /// or digit, up to 128 characters. Unique per account; fixed after creation.
            event_name: String,
            /// Name shown in the dashboard.
            display_name: String,
            /// How values are aggregated; fixed after creation.
            aggregation: MeterAggregation,
        }
        query {
            /// Account of the meter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Payload key that holds the value. Defaults to `value`; fixed after creation.
        value_key: String,
        /// Payload key that holds the customer id. Defaults to `customer_id`; fixed after creation.
        customer_key: String,
    }
}

params! {
    /// Filters of `meters().list(..)`.
    pub struct ListMeters {
        /// Page number, starting at 1.
        page: u32,
        /// Page size.
        limit: u32,
        /// Only meters with this status.
        status: MeterStatus,
        /// Account to read. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// The account a meter call acts on, for the `*_with` methods of `meters()`.
    pub struct MeterScope {
        /// Account of the meter. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// Parameters of `meters().update(..)`.
    pub struct UpdateMeter {
        query {
            /// Account of the meter. Defaults to the account of the API key.
            account_id: String,
        }
        /// Name shown in the dashboard.
        display_name: String,
        /// Status of the meter.
        status: MeterStatus,
        /// Fixed: accepted only with the stored value.
        event_name: String,
        /// Fixed: accepted only with the stored value.
        aggregation: MeterAggregation,
        /// Fixed: accepted only with the stored value.
        value_key: String,
        /// Fixed: accepted only with the stored value.
        customer_key: String,
    }
}

params! {
    /// Parameters of `meters().event_summaries(..)`.
    pub struct ListMeterEventSummaries {
        required {
            /// The customer whose usage is read.
            customer_id: String,
            /// Start of the range, ISO 8601 with an offset; floored to the window.
            start_time: String,
            /// End of the range, ISO 8601 with an offset; exclusive.
            end_time: String,
        }
        /// Size of the windows. Defaults to `day`.
        value_grouping_window: MeterValueGroupingWindow,
        /// Account of the meter. Defaults to the account of the API key.
        account_id: String,
    }
}

params! {
    /// One usage event.
    pub struct MeterEvent {
        required {
            /// Name of the event; the meter with this `event_name` counts it.
            event_name: String,
            /// When the usage happened, ISO 8601 with an offset. Must be within the last 35 days and at most 5
            /// minutes in the future.
            timestamp: String,
            /// The value under the meter's `value_key` and the customer id under its `customer_key`. At most
            /// 4096 bytes of JSON.
            payload: Metadata,
        }
        /// Deduplication key, unique per account (up to 255 characters). A repeat is answered `duplicate`.
        identifier: String,
    }
}

/// The events of `meter_events().ingest(..)`: one event, or a batch of 1 to 500.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum MeterEventsInput {
    /// One event, sent as the body itself. An invalid event fails the call.
    Single(MeterEvent),
    /// A batch, sent under `events`. Invalid events come back as `invalid` results.
    Batch(Vec<MeterEvent>),
}

impl Serialize for MeterEventsInput {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Batch<'a> {
            events: &'a [MeterEvent],
        }
        match self {
            MeterEventsInput::Single(event) => event.serialize(serializer),
            MeterEventsInput::Batch(events) => Batch { events }.serialize(serializer),
        }
    }
}

impl From<MeterEvent> for MeterEventsInput {
    fn from(event: MeterEvent) -> Self {
        MeterEventsInput::Single(event)
    }
}

impl From<Vec<MeterEvent>> for MeterEventsInput {
    fn from(events: Vec<MeterEvent>) -> Self {
        MeterEventsInput::Batch(events)
    }
}

params! {
    /// Parameters of `meter_events().ingest(..)`. `new` takes one [`MeterEvent`] or a `Vec` of them.
    pub struct IngestMeterEvents {
        required {
            /// The event or the batch.
            events: MeterEventsInput,
        }
        query {
            /// Account of the events. Defaults to the account of the API key.
            account_id: String,
        }
    }
}
