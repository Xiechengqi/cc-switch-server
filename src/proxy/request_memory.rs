use std::fmt;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use serde_json::Value;

use super::ProxyError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RequestMemoryComponent {
    InboundRaw,
    DecodedBody,
    NormalizedBody,
    TransportPending,
    SemanticPrelude,
    StreamRetainedState,
    ToolArguments,
    NormalizedEvent,
    WebSocketReadQueue,
    WebSocketWriteQueue,
    ReasoningReplay,
    GroundingCitation,
}

impl RequestMemoryComponent {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::InboundRaw => "inbound_raw",
            Self::DecodedBody => "decoded_body",
            Self::NormalizedBody => "normalized_body",
            Self::TransportPending => "transport_pending",
            Self::SemanticPrelude => "semantic_prelude",
            Self::StreamRetainedState => "stream_retained_state",
            Self::ToolArguments => "tool_arguments",
            Self::NormalizedEvent => "normalized_event",
            Self::WebSocketReadQueue => "websocket_read_queue",
            Self::WebSocketWriteQueue => "websocket_write_queue",
            Self::ReasoningReplay => "reasoning_replay",
            Self::GroundingCitation => "grounding_citation",
        }
    }
}

pub(super) use crate::infra::resident_memory::retained_json_bytes;

/// Conservative logical parser working set before allocating a Value. JSON
/// punctuation inside strings is payload, not a collection allocation. Exact
/// retained capacity replaces this estimate once parsing succeeds.
pub(super) fn json_parse_working_bytes(bytes: &[u8]) -> usize {
    let mut quoted = false;
    let mut escaped = false;
    let mut structural = 0usize;
    for &byte in bytes {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else if byte == b'"' {
            quoted = true;
        } else if matches!(byte, b'[' | b'{' | b',' | b':') {
            structural = structural.saturating_add(1);
        }
    }
    bytes
        .len()
        .saturating_mul(2)
        .saturating_add(structural.saturating_mul(128))
        .saturating_add(512)
}

/// Computes the exact compact JSON byte length without materializing another
/// serialized copy. Callers use it to reserve request memory before
/// `serde_json::to_vec` allocates the wire representation.
pub(super) fn serialized_json_bytes(value: &Value) -> usize {
    fn quoted_bytes(value: &str) -> usize {
        value.chars().fold(2_usize, |bytes, character| {
            let escaped = match character {
                '"' | '\\' | '\u{0008}' | '\u{000c}' | '\n' | '\r' | '\t' => 2,
                character if character <= '\u{001f}' => 6,
                character => character.len_utf8(),
            };
            bytes.saturating_add(escaped)
        })
    }

    match value {
        Value::Null => 4,
        Value::Bool(true) => 4,
        Value::Bool(false) => 5,
        Value::Number(number) => number.to_string().len(),
        Value::String(value) => quoted_bytes(value),
        Value::Array(values) => values
            .iter()
            .fold(2_usize, |bytes, value| {
                bytes
                    .saturating_add(serialized_json_bytes(value))
                    .saturating_add(1)
            })
            .saturating_sub(usize::from(!values.is_empty())),
        Value::Object(values) => values
            .iter()
            .fold(2_usize, |bytes, (key, value)| {
                bytes
                    .saturating_add(quoted_bytes(key))
                    .saturating_add(1)
                    .saturating_add(serialized_json_bytes(value))
                    .saturating_add(1)
            })
            .saturating_sub(usize::from(!values.is_empty())),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RequestMemorySnapshot {
    pub(super) limit_bytes: usize,
    pub(super) used_bytes: usize,
    pub(super) high_water_bytes: usize,
    pub(super) active_reservations: usize,
    pub(super) exhausted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RequestMemoryError {
    component: RequestMemoryComponent,
    requested_bytes: usize,
    used_bytes: usize,
    limit_bytes: usize,
}

impl RequestMemoryError {
    pub(super) fn into_proxy_error(self) -> ProxyError {
        tracing::warn!(
            component = self.component.as_str(),
            requested_bytes = self.requested_bytes,
            used_bytes = self.used_bytes,
            limit_bytes = self.limit_bytes,
            "request resident-memory budget exhausted"
        );
        ProxyError::request_memory_exhausted()
    }
}

impl fmt::Display for RequestMemoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "request memory budget exhausted for {}: requested {} bytes with {}/{} bytes resident",
            self.component.as_str(),
            self.requested_bytes,
            self.used_bytes,
            self.limit_bytes,
        )
    }
}

impl std::error::Error for RequestMemoryError {}

#[derive(Clone)]
pub(crate) struct RequestMemoryBudget {
    inner: Arc<RequestMemoryBudgetInner>,
}

struct RequestMemoryBudgetInner {
    state: Mutex<RequestMemoryState>,
    parent: crate::infra::resident_memory::ResidentMemoryBudget,
    timing: Mutex<Option<super::request_timing::ForwardTiming>>,
}

#[derive(Debug)]
struct RequestMemoryState {
    limit_bytes: usize,
    used_bytes: usize,
    high_water_bytes: usize,
    active_reservations: usize,
    exhausted: bool,
}

impl fmt::Debug for RequestMemoryBudget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequestMemoryBudget")
            .field("snapshot", &self.snapshot())
            .finish()
    }
}

impl RequestMemoryBudget {
    pub(super) fn new(limit_bytes: usize) -> Self {
        Self::with_parent(
            limit_bytes,
            crate::infra::resident_memory::process_resident_memory(),
        )
    }

    pub(super) fn with_parent(
        limit_bytes: usize,
        parent: crate::infra::resident_memory::ResidentMemoryBudget,
    ) -> Self {
        Self {
            inner: Arc::new(RequestMemoryBudgetInner {
                state: Mutex::new(RequestMemoryState {
                    limit_bytes: limit_bytes.max(1),
                    used_bytes: 0,
                    high_water_bytes: 0,
                    active_reservations: 0,
                    exhausted: false,
                }),
                parent,
                timing: Mutex::new(None),
            }),
        }
    }

    pub(super) fn reserve(
        &self,
        component: RequestMemoryComponent,
        bytes: usize,
    ) -> Result<RequestMemoryReservation, RequestMemoryError> {
        let reservation = RequestMemoryReservation {
            inner: Arc::new(RequestMemoryReservationInner {
                budget: self.clone(),
                component,
                state: Mutex::new(ReservationState {
                    bytes: 0,
                    released: false,
                }),
            }),
        };
        reservation.resize(bytes)?;
        Ok(reservation)
    }

    pub(super) fn set_timing(&self, timing: super::request_timing::ForwardTiming) {
        *self
            .inner
            .timing
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(timing);
    }

    /// An observation may be omitted when scratch cannot fit. Declining it
    /// must not poison the forwarding budget or change recovery eligibility.
    pub(super) fn reserve_observation_scratch(
        &self,
        bytes: usize,
    ) -> Option<RequestMemoryReservation> {
        let component = RequestMemoryComponent::StreamRetainedState;
        self.resize_inner(component, 0, bytes, false).ok()?;
        Some(RequestMemoryReservation {
            inner: Arc::new(RequestMemoryReservationInner {
                budget: self.clone(),
                component,
                state: Mutex::new(ReservationState {
                    bytes,
                    released: false,
                }),
            }),
        })
    }

    pub(super) fn timing(&self) -> Option<super::request_timing::ForwardTiming> {
        self.inner
            .timing
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(super) fn snapshot(&self) -> RequestMemorySnapshot {
        let state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        RequestMemorySnapshot {
            limit_bytes: state.limit_bytes,
            used_bytes: state.used_bytes,
            high_water_bytes: state.high_water_bytes,
            active_reservations: state.active_reservations,
            exhausted: state.exhausted,
        }
    }

    pub(super) fn is_exhausted(&self) -> bool {
        self.snapshot().exhausted
    }

    pub(super) fn remaining_bytes(&self) -> usize {
        let state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.exhausted {
            0
        } else {
            state
                .limit_bytes
                .saturating_sub(state.used_bytes)
                .min(self.inner.parent.remaining_bytes())
        }
    }

    pub(super) fn reject(
        &self,
        component: RequestMemoryComponent,
        requested_bytes: usize,
    ) -> RequestMemoryError {
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.exhausted = true;
        let requested_bytes = requested_bytes.max(1);
        crate::metrics::record_request_memory_reservation(
            component.as_str(),
            requested_bytes,
            "rejected",
        );
        RequestMemoryError {
            component,
            requested_bytes,
            used_bytes: state.used_bytes,
            limit_bytes: state.limit_bytes,
        }
    }

    /// Binds a reservation to the allocation backing `bytes`. Every clone or
    /// slice of the returned `Bytes` keeps the reservation alive until the
    /// final view is dropped, which matches downstream HTTP body ownership.
    pub(super) fn retain_bytes(
        &self,
        component: RequestMemoryComponent,
        bytes: Bytes,
    ) -> Result<Bytes, RequestMemoryError> {
        if bytes.is_empty() {
            return Ok(bytes);
        }
        let reservation = self.reserve(component, bytes.len())?;
        Ok(Bytes::from_owner(RequestMemoryBytes {
            bytes,
            _reservation: reservation,
        }))
    }

    fn resize(
        &self,
        component: RequestMemoryComponent,
        current: usize,
        next: usize,
    ) -> Result<(), RequestMemoryError> {
        self.resize_inner(component, current, next, true)
    }

    fn resize_inner(
        &self,
        component: RequestMemoryComponent,
        current: usize,
        next: usize,
        exhaust_on_failure: bool,
    ) -> Result<(), RequestMemoryError> {
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if next <= current {
            self.inner.parent.try_resize(current, next);
            let released = current - next;
            state.used_bytes = state.used_bytes.saturating_sub(released);
            if current > 0 && next == 0 {
                state.active_reservations = state.active_reservations.saturating_sub(1);
            }
            return Ok(());
        }

        let additional = next - current;
        if state.exhausted
            || additional > state.limit_bytes.saturating_sub(state.used_bytes)
            || !self.inner.parent.try_resize(current, next)
        {
            state.exhausted |= exhaust_on_failure;
            crate::metrics::record_request_memory_reservation(
                component.as_str(),
                additional,
                "rejected",
            );
            return Err(RequestMemoryError {
                component,
                requested_bytes: additional,
                used_bytes: state.used_bytes,
                limit_bytes: state.limit_bytes,
            });
        }

        if current == 0 {
            state.active_reservations = state.active_reservations.saturating_add(1);
        }
        state.used_bytes = state.used_bytes.saturating_add(additional);
        state.high_water_bytes = state.high_water_bytes.max(state.used_bytes);
        crate::metrics::record_request_memory_reservation(
            component.as_str(),
            additional,
            "reserved",
        );
        Ok(())
    }
}

struct RequestMemoryBytes {
    bytes: Bytes,
    _reservation: RequestMemoryReservation,
}

impl AsRef<[u8]> for RequestMemoryBytes {
    fn as_ref(&self) -> &[u8] {
        self.bytes.as_ref()
    }
}

impl Drop for RequestMemoryBudgetInner {
    fn drop(&mut self) {
        if let Some(timing) = self
            .timing
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
        {
            timing.request().owner_released();
        }
        let state = self
            .state
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        crate::metrics::record_request_memory_high_water(
            state.high_water_bytes,
            state.limit_bytes,
            state.exhausted,
        );
    }
}

#[derive(Clone)]
pub(crate) struct RequestMemoryReservation {
    inner: Arc<RequestMemoryReservationInner>,
}

struct RequestMemoryReservationInner {
    budget: RequestMemoryBudget,
    component: RequestMemoryComponent,
    state: Mutex<ReservationState>,
}

#[derive(Debug)]
struct ReservationState {
    bytes: usize,
    released: bool,
}

impl fmt::Debug for RequestMemoryReservation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        formatter
            .debug_struct("RequestMemoryReservation")
            .field("component", &self.inner.component)
            .field("bytes", &state.bytes)
            .field("released", &state.released)
            .finish()
    }
}

impl RequestMemoryReservation {
    pub(super) fn resize(&self, bytes: usize) -> Result<(), RequestMemoryError> {
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.released {
            return Ok(());
        }
        self.inner
            .budget
            .resize(self.inner.component, state.bytes, bytes)?;
        state.bytes = bytes;
        Ok(())
    }

    pub(super) fn bytes(&self) -> usize {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .bytes
    }

    pub(crate) fn budget(&self) -> RequestMemoryBudget {
        self.inner.budget.clone()
    }

    /// Transfers this reservation to the allocation backing `bytes`. This is
    /// used when an already-accounted transport buffer becomes the response
    /// body without allocating a decoded copy.
    pub(super) fn retain_bytes(self, bytes: Bytes) -> Bytes {
        if bytes.is_empty() {
            return bytes;
        }
        Bytes::from_owner(RequestMemoryBytes {
            bytes,
            _reservation: self,
        })
    }

    pub(super) fn release(&self) {
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.released {
            return;
        }
        let _ = self
            .inner
            .budget
            .resize(self.inner.component, state.bytes, 0);
        state.bytes = 0;
        state.released = true;
    }
}

impl Drop for RequestMemoryReservationInner {
    fn drop(&mut self) {
        let state = self
            .state
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.released || state.bytes == 0 {
            return;
        }
        let _ = self.budget.resize(self.component, state.bytes, 0);
        state.bytes = 0;
        state.released = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_r4_child_parent_growth_is_atomic_sticky_and_releases_on_cancel() {
        use crate::infra::resident_memory::ResidentMemoryBudget;
        let parent = ResidentMemoryBudget::new(Some(100));
        let first = RequestMemoryBudget::with_parent(80, parent.clone());
        let second = RequestMemoryBudget::with_parent(80, parent.clone());
        let raw = first
            .reserve(RequestMemoryComponent::InboundRaw, 60)
            .unwrap();
        let other = second
            .reserve(RequestMemoryComponent::DecodedBody, 30)
            .unwrap();
        assert!(other.resize(50).is_err());
        assert_eq!(second.snapshot().used_bytes, 30);
        assert_eq!(other.bytes(), 30);
        assert_eq!(parent.snapshot().used_bytes, 90);
        assert_eq!(parent.snapshot().active_reservations, 2);
        assert_eq!(parent.snapshot().rejections, 1);
        assert!(second.is_exhausted());
        other.resize(10).unwrap();
        assert!(other.resize(11).is_err());
        assert_eq!(parent.snapshot().used_bytes, 70);
        drop(raw);
        drop(other);
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert_eq!(parent.snapshot().active_reservations, 0);
        // Rejection by the child must not leave a temporary charge in the parent.
        assert!(first
            .reserve(RequestMemoryComponent::ToolArguments, 81)
            .is_err());
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert_eq!(parent.snapshot().rejections, 1);
    }

    #[test]
    fn request_budget_accounts_resizes_and_releases_once_across_clones() {
        let budget = RequestMemoryBudget::new(100);
        let raw = budget
            .reserve(RequestMemoryComponent::InboundRaw, 40)
            .unwrap();
        let raw_clone = raw.clone();
        let normalized = budget
            .reserve(RequestMemoryComponent::NormalizedBody, 30)
            .unwrap();
        assert_eq!(budget.snapshot().used_bytes, 70);
        assert_eq!(budget.snapshot().active_reservations, 2);

        normalized.resize(10).unwrap();
        assert_eq!(budget.snapshot().used_bytes, 50);
        drop(raw);
        assert_eq!(budget.snapshot().used_bytes, 50);
        drop(raw_clone);
        assert_eq!(budget.snapshot().used_bytes, 10);
        normalized.release();
        normalized.release();
        assert_eq!(budget.snapshot().used_bytes, 0);
        assert_eq!(budget.snapshot().active_reservations, 0);
        assert_eq!(budget.snapshot().high_water_bytes, 70);
    }

    #[test]
    fn exhaustion_is_sticky_but_release_always_returns_capacity() {
        let budget = RequestMemoryBudget::new(64);
        let raw = budget
            .reserve(RequestMemoryComponent::InboundRaw, 48)
            .unwrap();
        let error = budget
            .reserve(RequestMemoryComponent::DecodedBody, 17)
            .unwrap_err();
        assert_eq!(error.component, RequestMemoryComponent::DecodedBody);
        assert!(budget.is_exhausted());
        assert!(budget
            .reserve(RequestMemoryComponent::NormalizedBody, 1)
            .is_err());
        drop(raw);
        assert_eq!(budget.snapshot().used_bytes, 0);
        assert!(budget.is_exhausted());
    }

    #[test]
    fn exhaustion_maps_to_a_stable_capacity_error_without_content() {
        let budget = RequestMemoryBudget::new(8);
        let error = budget
            .reserve(RequestMemoryComponent::ToolArguments, 9)
            .unwrap_err()
            .into_proxy_error();
        assert_eq!(error.status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(error.error_code(), "tokenswitch_request_memory_exhausted");
        assert_eq!(error.retry_after_seconds(), Some(1));
        assert_eq!(
            error.client_message(),
            "Request resident-memory capacity exhausted; retry later"
        );
    }

    #[test]
    fn retained_bytes_release_only_after_the_last_view_is_dropped() {
        let budget = RequestMemoryBudget::new(32);
        let retained = budget
            .retain_bytes(
                RequestMemoryComponent::NormalizedEvent,
                Bytes::from_static(b"response"),
            )
            .unwrap();
        let view = retained.slice(0..4);
        assert_eq!(budget.snapshot().used_bytes, 8);

        drop(retained);
        assert_eq!(budget.snapshot().used_bytes, 8);
        drop(view);
        assert_eq!(budget.snapshot().used_bytes, 0);
    }

    #[test]
    fn existing_reservation_can_follow_the_accounted_bytes() {
        let budget = RequestMemoryBudget::new(32);
        let reservation = budget
            .reserve(RequestMemoryComponent::TransportPending, 8)
            .unwrap();
        let retained = reservation.retain_bytes(Bytes::from_static(b"response"));
        let retained_clone = retained.clone();
        assert_eq!(budget.snapshot().used_bytes, 8);
        drop(retained);
        assert_eq!(budget.snapshot().used_bytes, 8);
        drop(retained_clone);
        assert_eq!(budget.snapshot().used_bytes, 0);
    }

    #[test]
    fn explicit_rejection_is_sticky_and_reports_only_sizes() {
        let budget = RequestMemoryBudget::new(16);
        let error = budget.reject(RequestMemoryComponent::DecodedBody, 17);
        assert_eq!(error.component, RequestMemoryComponent::DecodedBody);
        assert_eq!(error.requested_bytes, 17);
        assert!(budget.is_exhausted());
        assert_eq!(budget.remaining_bytes(), 0);
        assert!(budget
            .reserve(RequestMemoryComponent::NormalizedBody, 1)
            .is_err());
    }

    #[test]
    fn serialized_json_size_matches_compact_serde_output() {
        let values = [
            serde_json::json!(null),
            serde_json::json!({"plain": [true, false, 42, 1.25]}),
            serde_json::json!({"escaped\nkey": "quote=\" slash=\\ control=\u{0001}"}),
            serde_json::json!({"unicode": "你好🙂"}),
        ];
        for value in values {
            assert_eq!(
                serialized_json_bytes(&value),
                serde_json::to_vec(&value).unwrap().len(),
                "value={value}"
            );
        }
    }
}
