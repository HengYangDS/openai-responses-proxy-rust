//! Relay runtime context: one owner for the state a listener instance uses.
//!
//! The context is passed at the crate boundary and bound on the current thread only for the
//! duration of one relay call; relay code does not spawn work onto other threads.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use openai_responses_proxy_rust_runtime::errors;
use serde_json::Value;

use super::admission::{AdmissionState, HandlerGuard};
use super::clock::Clock;
use super::cooldown::CooldownState;
use super::operational_log::Throttle;
use super::settings::{self, RelaySettings};
use super::telemetry::TelemetryState;
use super::transport::DownstreamTransport;
use super::upstream_client::UpstreamState;

/// One relay runtime context: settings, admission, cooldown, telemetry, and upstream state.
pub struct RelayContext {
    pub(crate) settings: RelaySettings,
    pub(crate) admission: Arc<AdmissionState>,
    pub(crate) clock: Arc<Clock>,
    pub(crate) cooldown: CooldownState,
    pub(crate) telemetry: TelemetryState,
    pub(crate) throttle: Throttle,
    pub(crate) upstream: UpstreamState,
    pub(crate) log_bytes: AtomicU64,
}

impl fmt::Debug for RelayContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RelayContext")
            .finish_non_exhaustive()
    }
}

impl RelayContext {
    /// Build a context from the runtime environment source; invalid settings keep defaults.
    #[must_use]
    pub fn from_source(source: HashMap<String, String>) -> Arc<Self> {
        Arc::new(Self {
            settings: RelaySettings::from_source(&source),
            admission: Arc::new(AdmissionState::new()),
            clock: Arc::new(Clock::new()),
            cooldown: CooldownState::new(),
            telemetry: TelemetryState::new(),
            throttle: Throttle::new(settings::LOCAL_CLIENT_REFUSAL_LOG_SECONDS),
            upstream: UpstreamState::new(),
            log_bytes: AtomicU64::new(0),
        })
    }

    /// Count one in-flight handler until the guard drops.
    pub fn begin_handler(&self) -> HandlerGuard {
        self.admission.begin_handler()
    }

    /// Counters shown by the status endpoint.
    pub fn snapshot(&self) -> Value {
        self.admission.snapshot()
    }

    /// Relay one data request, binding this context on the current thread for the call.
    pub fn relay(
        self: &Arc<Self>,
        handler: &mut Value,
        transport: &dyn DownstreamTransport,
        method: String,
    ) -> errors::Result<()> {
        let _scope = scope(self);
        super::responses::relay(handler, transport, &method)
    }

    /// Build the status document from this context.
    pub fn status(
        &self,
        release: String,
        serving_payload_sha256: Option<String>,
        release_receipt_sha256: Option<String>,
        admission: Value,
        runtime_identity: Value,
        resolver: Value,
    ) -> errors::Result<Value> {
        self.telemetry.status(
            &release,
            serving_payload_sha256.as_deref(),
            release_receipt_sha256.as_deref(),
            &admission,
            &runtime_identity,
            &resolver,
        )
    }

    /// Resolver diagnostics.
    pub fn resolver_status(&self) -> Value {
        super::upstream::resolver_status()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<RelayContext>>> = const { RefCell::new(None) };
    #[cfg(test)]
    static TEST_DEFAULT: RefCell<Option<Arc<RelayContext>>> = const { RefCell::new(None) };
}

/// Binds one relay context on the current thread until the guard drops.
pub(crate) struct ContextScope {
    previous: Option<Arc<RelayContext>>,
    not_send: PhantomData<*const ()>,
}

impl fmt::Debug for ContextScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ContextScope")
            .finish_non_exhaustive()
    }
}

/// Bind `context` on the current thread for the guard's lifetime.
pub(crate) fn scope(context: &Arc<RelayContext>) -> ContextScope {
    let previous = CURRENT.with(|cell| cell.replace(Some(Arc::clone(context))));
    ContextScope {
        previous,
        not_send: PhantomData,
    }
}

impl Drop for ContextScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CURRENT.with(|cell| {
            *cell.borrow_mut() = previous;
        });
    }
}

pub(crate) fn current() -> Arc<RelayContext> {
    if let Some(context) = CURRENT.with(|cell| cell.borrow().clone()) {
        return context;
    }
    #[cfg(test)]
    {
        TEST_DEFAULT.with(|cell| {
            let mut slot = cell.borrow_mut();
            Arc::clone(slot.get_or_insert_with(|| RelayContext::from_source(HashMap::new())))
        })
    }
    #[cfg(not(test))]
    {
        panic!("relay context is not bound on this thread")
    }
}

#[cfg(test)]
mod tests {
    use super::super::{admission, clock, telemetry};
    use super::*;
    use serde_json::json;

    #[test]
    fn separate_contexts_keep_independent_state() {
        let first = RelayContext::from_source(HashMap::new());
        let second = RelayContext::from_source(HashMap::new());
        {
            let _scope = scope(&first);
            assert_eq!(admission::next_request_id(), 1);
            assert_eq!(admission::next_request_id(), 2);
            telemetry::record_counter("responses_received", 3);
            let request = admission::admit_response();
            assert_eq!(request.active(), 1);
            assert_eq!(first.snapshot()["active_responses"], 1);
            assert_eq!(second.snapshot()["active_responses"], 0);
            let _ = request.release();
            assert_eq!(first.snapshot()["active_responses"], 0);
            let _frozen = clock::freeze(1000.0);
            assert_eq!(clock::monotonic(), 1000.0);
        }
        assert!(first.clock.monotonic() >= clock::MONOTONIC_BASE);
        {
            let _scope = scope(&second);
            assert_eq!(admission::next_request_id(), 1);
            telemetry::record_counter("responses_received", 1);
            assert!(clock::monotonic() >= clock::MONOTONIC_BASE);
            assert_ne!(clock::monotonic(), 1000.0);
        }
        let counters = |context: &Arc<RelayContext>| {
            context
                .status(
                    "0.0.0".to_string(),
                    None,
                    None,
                    context.snapshot(),
                    json!({}),
                    json!({}),
                )
                .unwrap()["counters"]["responses_received"]
                .clone()
        };
        assert_eq!(counters(&first), 3);
        assert_eq!(counters(&second), 1);
    }
}
