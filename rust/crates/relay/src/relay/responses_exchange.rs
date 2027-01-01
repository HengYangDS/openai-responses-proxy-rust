//! Catalog relay helpers for the Responses relay.

use openai_responses_proxy_rust_runtime::errors;
use serde_json::Value;

use super::addressing;
use super::downstream;
use super::exchange;
use super::operational_log;
use super::responses::handler_path;
use super::transport::DownstreamTransport;
use super::{encoded, settings, telemetry};

pub(super) fn relay_catalog(
    handler: &Value,
    transport: &dyn DownstreamTransport,
    request_id: i64,
    target: &addressing::Target,
    headers: &Value,
) -> errors::Result<()> {
    let deadline = super::clock::monotonic() + settings::catalog_timeout().get();
    let response = match exchange::open_readonly(&target.url, "GET", headers, deadline) {
        Ok(response) => response,
        Err(error) => {
            let expired =
                exchange::is_exchange_deadline(&error) || super::clock::monotonic() >= deadline;
            let (code, status) = if expired {
                ("catalog_deadline_exceeded", 504)
            } else {
                ("catalog_transport_error", 502)
            };
            telemetry::record_failure(code);
            downstream::send_catalog_failure(
                transport,
                status,
                code,
                settings::catalog_timeout().get(),
            )?;
            let path = handler_path(handler)?;
            operational_log::log(&format!(
                "req={request_id} event={code} upstream={} exception={} path={}",
                target.origin,
                error.class(),
                operational_log::safe_request_path(&path),
            ));
            return Ok(());
        }
    };
    let status = encoded::get_attr(&response, "status")
        .ok()
        .and_then(|v| encoded::as_int(&v))
        .unwrap_or(0);
    if status >= 400 {
        telemetry::record_failure(&format!("catalog_http_{status}"));
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_http_terminal upstream={} status={status} path={}",
            target.origin,
            operational_log::safe_request_path(&path),
        ));
    }
    let mut log_failure = |detail: &str| -> errors::Result<()> {
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_body_failed upstream={} {detail} path={}",
            target.origin,
            operational_log::safe_request_path(&path),
        ));
        Ok(())
    };
    let mut deadline_failure = |error: &str| -> errors::Result<()> {
        telemetry::record_failure("catalog_deadline_exceeded");
        downstream::send_catalog_failure(
            transport,
            504,
            "catalog_deadline_exceeded",
            settings::catalog_timeout().get(),
        )?;
        let path = handler_path(handler)?;
        operational_log::log(&format!(
            "req={request_id} event=catalog_deadline_exceeded upstream={} exception={} path={}",
            target.origin,
            error,
            operational_log::safe_request_path(&path),
        ));
        Ok(())
    };
    downstream::relay_readonly_body(
        transport,
        &response,
        deadline,
        settings::catalog_max_bytes(),
        &mut log_failure,
        Some(&mut deadline_failure),
    )
}
