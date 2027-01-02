//! Validated Server-Sent Events relay helpers.

use serde_json::{Value, json};

use super::clock;
use super::encoded;
use super::settings;
use super::transport::DownstreamTransport;
use super::{operational_log, telemetry, upstream};
use openai_responses_proxy_rust_protocol::protocol;
use openai_responses_proxy_rust_runtime::errors;

const HELD_TYPES: [&str; 2] = ["response.created", "response.in_progress"];
const TERMINALS: [&str; 4] = [
    "response.completed",
    "response.failed",
    "response.incomplete",
    "error",
];

pub(crate) struct StreamResult {
    pub terminal: Option<String>,
    pub events: i64,
    pub wrote_downstream: bool,
    pub detail: String,
    pub error: Option<errors::ProductError>,
    pub failure_code: String,
    pub upstream_request_id: String,
    pub last_event_type: String,
    pub error_code: String,
    pub provider_bound_refusal: bool,
}

struct LimitError;

fn require_buffer_budget(size: i64) -> Result<(), LimitError> {
    if size > settings::sse_buffer_max_bytes() {
        Err(LimitError)
    } else {
        Ok(())
    }
}

fn pop_event(buffer: &[u8], start: usize) -> Result<Option<usize>, LimitError> {
    let markers: [&[u8]; 3] = [b"\n\n", b"\r\n\r\n", b"\r\r"];
    let mut best: Option<(usize, usize)> = None;
    for marker in markers {
        if let Some(index) = find_from(buffer, marker, start) {
            let candidate = (index, marker.len());
            if best.is_none_or(|current| candidate < current) {
                best = Some(candidate);
            }
        }
    }
    let Some((index, length)) = best else {
        require_buffer_budget(buffer.len() as i64)?;
        return Ok(None);
    };
    let boundary = index + length;
    require_buffer_budget(boundary as i64)?;
    Ok(Some(boundary))
}

fn find_from(buffer: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if needle.is_empty() || buffer.len() < needle.len() {
        return None;
    }
    let mut index = start.min(buffer.len() - needle.len() + 1);
    while index + needle.len() <= buffer.len() {
        if &buffer[index..index + needle.len()] == needle {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn chunk_frame(data: &[u8]) -> Vec<u8> {
    let mut out = format!("{:X}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

fn validation_reason(error: &errors::ProductError) -> String {
    if error.is_class(errors::RESPONSE_VALIDATION)
        && error.message().contains("invalid_responses_event")
    {
        "invalid_responses_event".to_string()
    } else {
        "unknown".to_string()
    }
}

struct StreamState {
    event_count: i64,
    terminal_event: Option<String>,
    upstream_detail: String,
    upstream_error: Option<errors::ProductError>,
    failure_code: String,
    upstream_request_id: String,
    last_event_type: String,
    error_code: String,
    provider_bound_refusal: bool,
    wrote_downstream: bool,
    prelude: Vec<u8>,
    prelude_bytes: i64,
    first_data: Vec<u8>,
    pending_release: bool,
    deadline: f64,
}

type FirstWrite<'a> = &'a mut dyn FnMut(&Value, &[u8]) -> errors::Result<()>;

impl StreamState {
    fn buffer_limit(&mut self, error: errors::ProductError) {
        self.terminal_event = None;
        self.upstream_detail = "buffer_limit".to_string();
        self.failure_code = "stream_buffer_limit".to_string();
        self.upstream_error = Some(error);
    }

    fn emit(&mut self, data: &[u8], hold: bool) -> errors::Result<()> {
        let held = hold && !self.wrote_downstream && !self.pending_release;
        if held {
            require_buffer_budget(self.prelude_bytes + data.len() as i64).map_err(|_| {
                errors::labelled(
                    errors::STREAM_BUFFER_LIMIT,
                    "Pending SSE data exceeds its byte budget",
                )
            })?;
            self.prelude.extend_from_slice(&chunk_frame(data));
            self.prelude_bytes += data.len() as i64;
            return Ok(());
        }
        if !self.wrote_downstream && !self.pending_release {
            self.first_data.clear();
            self.first_data.extend_from_slice(data);
        }
        self.prelude.extend_from_slice(&chunk_frame(data));
        self.pending_release = true;
        Ok(())
    }

    fn flush(
        &mut self,
        transport: &dyn DownstreamTransport,
        on_first_write: FirstWrite<'_>,
        response: &Value,
    ) -> errors::Result<()> {
        if !self.pending_release {
            return Ok(());
        }
        let deadline = self.deadline;
        let first = std::mem::take(&mut self.first_data);
        let pending = std::mem::take(&mut self.prelude);
        self.prelude_bytes = 0;
        self.pending_release = false;
        super::downstream::with_write_deadline(transport, deadline, || {
            if !self.wrote_downstream {
                on_first_write(response, &first)?;
                self.wrote_downstream = true;
            }
            super::downstream::write_handler(transport, &pending)
        })
    }

    fn flush_if_released(
        &mut self,
        transport: &dyn DownstreamTransport,
        on_first_write: FirstWrite<'_>,
        response: &Value,
    ) -> errors::Result<()> {
        if self.pending_release {
            self.flush(transport, on_first_write, response)
        } else {
            self.prelude.clear();
            self.prelude_bytes = 0;
            Ok(())
        }
    }

    fn process_event(&mut self, event: &[u8], hold_provider_bound: bool) -> errors::Result<()> {
        let payload = match protocol::sse_event_data(event) {
            Ok(payload) => payload,
            Err(error) => {
                self.upstream_detail = "projection_failed".to_string();
                self.failure_code = validation_reason(&error);
                self.upstream_error = Some(error);
                return Ok(());
            }
        };
        self.event_count += 1;
        let event_type = payload
            .as_object()
            .and_then(|map| map.get("type"))
            .and_then(encoded::str_text)
            .unwrap_or_default();
        self.last_event_type = protocol::event_type_label(&Value::String(event_type.clone()))?;
        if TERMINALS.contains(&event_type.as_str()) {
            self.terminal_event = Some(event_type.clone());
        }
        if event_type == "error" {
            self.error_code = protocol::stream_error_code(&payload)?;
        }
        let response_body = payload
            .as_object()
            .and_then(|map| map.get("response"))
            .filter(|value| value.is_object());
        let error = response_body
            .and_then(|body| body.as_object())
            .and_then(|map| map.get("error"))
            .unwrap_or(&Value::Null);
        if event_type == "response.failed" {
            let diagnostic = protocol::failure_diagnostic(error)?;
            let parts = openai_responses_proxy_rust_runtime::json_value::tuple_items(&diagnostic);
            if let Some(parts) = parts {
                self.failure_code = parts
                    .first()
                    .and_then(encoded::str_text)
                    .unwrap_or_else(|| "unknown".to_string());
                self.upstream_request_id = parts
                    .get(1)
                    .and_then(encoded::str_text)
                    .unwrap_or_else(|| "none".to_string());
            }
        }
        let nested_code = protocol::stream_error_code(&json!({"error": error}))?;
        let provider_bound = (event_type == "error"
            && self.error_code == "invalid_encrypted_content")
            || (event_type == "response.failed" && nested_code == "invalid_encrypted_content");
        self.provider_bound_refusal = self.provider_bound_refusal || provider_bound;
        let retryable = event_type == "response.failed"
            && self.failure_code == "server_error"
            && response_body.is_some_and(|body| {
                body.as_object()
                    .is_some_and(|map| !encoded::truthy(map.get("output").unwrap_or(&Value::Null)))
            });
        let hold = payload.is_null()
            || HELD_TYPES.contains(&event_type.as_str())
            || retryable
            || (provider_bound && hold_provider_bound && !self.wrote_downstream);
        self.emit(event, hold)
    }
}

pub(crate) fn read_one_stream(
    transport: &dyn DownstreamTransport,
    response: &Value,
    on_first_write: FirstWrite<'_>,
    deadline: Option<f64>,
    hold_provider_bound: bool,
) -> errors::Result<StreamResult> {
    let deadline =
        deadline.unwrap_or_else(|| clock::monotonic() + settings::upstream_timeout().get());
    let mut state = StreamState {
        event_count: 0,
        terminal_event: None,
        upstream_detail: "eof".to_string(),
        upstream_error: None,
        failure_code: "unknown".to_string(),
        upstream_request_id: "none".to_string(),
        last_event_type: "none".to_string(),
        error_code: "unknown".to_string(),
        provider_bound_refusal: false,
        wrote_downstream: false,
        prelude: Vec::new(),
        prelude_bytes: 0,
        first_data: Vec::new(),
        pending_release: false,
        deadline,
    };
    let mut buffer: Vec<u8> = Vec::new();
    loop {
        let mut clean_end = false;
        let chunk_result = upstream::read_chunk(
            response,
            deadline,
            8192,
            Some(settings::upstream_read_timeout().get()),
        );
        let chunk = match chunk_result {
            Ok(bytes) => {
                clean_end = bytes.is_empty();
                bytes
            }
            Err(error) if error.is_class(upstream::INCOMPLETE_RESPONSE) => {
                state.upstream_detail = "incomplete_read".to_string();
                Vec::new()
            }
            Err(error) if error.is_class(upstream::EXCHANGE_DEADLINE) => {
                state.upstream_detail = "timeout".to_string();
                state.upstream_error = Some(error);
                state.upstream_detail = "deadline".to_string();
                break;
            }
            Err(error) => {
                state.upstream_detail = "read_error".to_string();
                state.upstream_error = Some(error);
                Vec::new()
            }
        };
        let search_start = buffer.len().saturating_sub(3);
        buffer.extend_from_slice(&chunk);
        let mut limit_hit = false;
        loop {
            match pop_event(&buffer, search_start) {
                Err(LimitError) => {
                    state.flush_if_released(transport, on_first_write, response)?;
                    state.buffer_limit(errors::labelled(
                        errors::STREAM_BUFFER_LIMIT,
                        "Pending SSE data exceeds its byte budget",
                    ));
                    buffer.clear();
                    limit_hit = true;
                    break;
                }
                Ok(None) => break,
                Ok(Some(boundary)) => {
                    let processed = state.process_event(&buffer[..boundary], hold_provider_bound);
                    buffer.drain(..boundary);
                    if let Err(error) = processed {
                        if error.is_class(errors::STREAM_BUFFER_LIMIT) {
                            state.flush_if_released(transport, on_first_write, response)?;
                            state.buffer_limit(error);
                            buffer.clear();
                            limit_hit = true;
                            break;
                        }
                        state.flush(transport, on_first_write, response)?;
                        return Err(error);
                    }
                    if state.terminal_event.is_some()
                        || state.upstream_detail == "projection_failed"
                    {
                        buffer.clear();
                        break;
                    }
                }
            }
        }
        if limit_hit {
            break;
        }
        if !buffer.is_empty() && clean_end && state.upstream_detail == "eof" {
            let terminator: &[u8] = if buffer.ends_with(b"\n") {
                b"\n"
            } else {
                b"\n\n"
            };
            let mut event = std::mem::take(&mut buffer);
            event.extend_from_slice(terminator);
            let result = state.process_event(&event, hold_provider_bound);
            if let Err(error) = result {
                if error.is_class(errors::STREAM_BUFFER_LIMIT) {
                    state.flush_if_released(transport, on_first_write, response)?;
                    state.buffer_limit(error);
                    break;
                }
                state.flush(transport, on_first_write, response)?;
                return Err(error);
            }
        }
        if !limit_hit {
            state.flush(transport, on_first_write, response)?;
        }
        if chunk.is_empty()
            || state.terminal_event.is_some()
            || state.upstream_detail == "projection_failed"
        {
            break;
        }
    }
    let detail = match &state.terminal_event {
        Some(terminal) => terminal
            .rsplit_once('.')
            .map_or(terminal.clone(), |(_, tail)| tail.to_string()),
        None => state.upstream_detail.clone(),
    };
    Ok(StreamResult {
        terminal: state.terminal_event,
        events: state.event_count,
        wrote_downstream: state.wrote_downstream,
        detail,
        error: state.upstream_error,
        failure_code: state.failure_code,
        upstream_request_id: state.upstream_request_id,
        last_event_type: state.last_event_type,
        error_code: state.error_code,
        provider_bound_refusal: state.provider_bound_refusal,
    })
}

pub(crate) fn record_stream_failure(
    result: &StreamResult,
    request_id: i64,
    path: &str,
    attempt: i64,
    defer_provider_bound: bool,
) -> errors::Result<()> {
    if result.terminal.as_deref() == Some("response.failed") && !defer_provider_bound {
        let code = &result.failure_code;
        telemetry::record_upstream_classification(&format!("sse_{code}"));
        operational_log::log(&format!(
            "req={request_id} event=sse_upstream_failed code={code} upstream_request_id={} committed={} attempt={attempt} path={}",
            result.upstream_request_id,
            super::exchange::bool_text(result.wrote_downstream),
            operational_log::safe_request_path(path),
        ));
    }
    if result.provider_bound_refusal {
        telemetry::record_upstream_classification("provider_bound_encrypted_content");
    }
    Ok(())
}

pub(crate) fn record_stream_outcome(
    result: &StreamResult,
    pre_content_exhausted: bool,
    outcome_unknown: bool,
) {
    if result.terminal.as_deref() == Some("response.completed") {
        telemetry::record_counter("streams_completed", 1);
        telemetry::record_counter("responses_completed", 1);
    } else if result.terminal.as_deref() == Some("response.incomplete") {
        telemetry::record_counter("streams_incomplete", 1);
        telemetry::record_failure("stream_response_incomplete");
    } else {
        telemetry::record_counter("streams_failed", 1);
        let detail = &result.detail;
        if detail == "projection_failed" {
            telemetry::record_counter("stream_projection_failures", 1);
            telemetry::record_failure("stream_projection_failed");
        } else if outcome_unknown {
            // The exchange owner reports the outcome-unknown failure once.
        } else if pre_content_exhausted {
            telemetry::record_counter("streams_pre_content_exhausted", 1);
            telemetry::record_failure("stream_pre_content_exhausted");
        } else {
            telemetry::record_failure(&format!("stream_{detail}"));
        }
    }
}

#[cfg(test)]
mod tests;
