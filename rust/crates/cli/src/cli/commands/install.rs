//! Install and upgrade command.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::{
    artifact, command as lifecycle_command, context, deployment, generation, native, records,
    runtime_spec, transaction::execution,
};
use openai_responses_proxy_rust_serving::serving::identity as payload_identity;

use super::super::application::Options;
use super::{
    CommandError, command_path_for, error_detail, expected_identity, lifecycle_failure,
    runtime_matches_identity, service_failure,
};

pub(super) fn install_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let asset = options.asset.as_deref().unwrap_or("");
    if !Path::new(asset).is_file() {
        return Err(CommandError::install_input(
            "native release archive is unavailable",
        ));
    }
    let trust_anchor = options.trust_anchor.as_deref().unwrap_or("");
    if !Path::new(trust_anchor).is_file() {
        return Err(CommandError::install_input(
            "release trust anchor is unavailable",
        ));
    }
    let artifact = artifact::admit(Path::new(asset), Path::new(trust_anchor))
        .map_err(|error| CommandError::install_input(error_detail(&error)))?;
    if let Some(state) = records::status(ctx).map_err(lifecycle_failure)? {
        if state.get("state").and_then(Value::as_str) == Some("invalid") {
            return Err(CommandError::recovery_state(
                "payload transaction evidence is invalid; preserve it for diagnosis",
            ));
        }
        return Err(CommandError::recovery_required(
            "complete payload recovery before installing",
        ));
    }
    let installed = records::read_installed(ctx).map_err(lifecycle_failure)?;
    if let Some(installed_value) = &installed {
        let installed_version =
            records::require_version(installed_value).map_err(lifecycle_failure)?;
        if installed_version == artifact.version {
            let control = generation::selected_context(ctx)
                .map_err(lifecycle_failure)?
                .ok_or_else(|| {
                    CommandError::lifecycle(
                        "requested artifact is not the verified active installation",
                    )
                })?;
            let committed = payload_identity::committed_payload(Path::new(&control.executable))
                .ok_or_else(|| {
                    CommandError::lifecycle("installed control-plane identity is invalid")
                })?;
            if committed.release_receipt_sha256 != artifact.receipt_sha256
                || committed.serving_payload_sha256 != artifact.serving_payload_sha256
            {
                return Err(CommandError::lifecycle(
                    "requested artifact is not the verified active installation",
                ));
            }
            let adapter = native::adapter();
            let configured = adapter
                .configured_executable(ctx)
                .map_err(service_failure)?;
            let configured_matches = configured.as_deref().is_some_and(|path| {
                runtime_spec::normalized_path(Path::new(path))
                    == runtime_spec::normalized_path(Path::new(&control.executable))
            });
            let observed = deployment::read_runtime(ctx);
            if configured_matches && runtime_matches_identity(observed.as_ref(), &committed) {
                return Ok(json!({"state": "unchanged", "release": artifact.version}));
            }
            let command_path = command_path_for(ctx, Some(installed_value))?;
            let command_state =
                lifecycle_command::status(&command_path, Path::new(&control.executable))
                    .map_err(lifecycle_failure)?;
            let command_ok = matches!(
                command_state.get("state").and_then(Value::as_str),
                Some("owned" | "absent")
            );
            let service = adapter.status(ctx).map_err(service_failure)?;
            if command_ok && matches!(service.as_str(), "absent" | "stopped" | "installed") {
                lifecycle_command::project(&command_path, Path::new(&control.executable), None)
                    .map_err(lifecycle_failure)?;
                adapter.install(&control).map_err(service_failure)?;
                let runtime = deployment::wait_for_serving_runtime(
                    ctx,
                    &control,
                    &expected_identity(&committed),
                    &deployment::read_runtime,
                    Duration::from_secs_f64(options.timeout_seconds),
                )
                .map_err(CommandError::lifecycle)?;
                return Ok(json!({"state": "installed", "runtime": runtime}));
            }
            return Err(CommandError::lifecycle(
                "requested artifact is not the verified active installation",
            ));
        }
    }
    let previous_control = generation::selected_context(ctx).map_err(lifecycle_failure)?;
    let previous_expected = previous_control
        .as_ref()
        .and_then(|control| payload_identity::committed_payload(Path::new(&control.executable)))
        .map(|identity| expected_identity(&identity));
    let mut transaction = execution::begin(ctx, artifact).map_err(lifecycle_failure)?;
    let fresh = transaction.fresh();
    let runtime = deployment::install(
        ctx,
        &mut transaction,
        native::adapter().as_ref(),
        &deployment::read_runtime,
        Duration::from_secs_f64(options.timeout_seconds),
        previous_control.as_ref(),
        previous_expected.as_ref(),
    )
    .map_err(CommandError::lifecycle)?;
    Ok(json!({
        "state": if fresh { "installed" } else { "upgraded" },
        "runtime": runtime,
    }))
}
