//! Reload, recovery, rollback, and uninstall commands.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::{
    command as lifecycle_command, context, deployment, generation, native, records, runtime_spec,
    transaction::{completion as transaction_completion, purge, retained},
};
use openai_responses_proxy_rust_serving::serving::identity as payload_identity;

use super::super::application::Options;
use super::{
    CommandError, command_path_for, error_detail, expected_identity, lexists, lifecycle_failure,
    runtime_matches_identity, service_failure, status,
};

fn stop_candidate_for_recovery(
    ctx: &context::InstallationContext,
    journal: &Value,
) -> Result<usize, CommandError> {
    let Some(generation_id) = journal.get("transaction_id").and_then(Value::as_str) else {
        return Ok(0);
    };
    let candidate = generation::context(ctx, generation_id).map_err(lifecycle_failure)?;
    let adapter = native::adapter();
    match adapter.configured_executable(ctx) {
        Ok(Some(configured)) => {
            if runtime_spec::normalized_path(Path::new(&configured))
                == runtime_spec::normalized_path(Path::new(&candidate.executable))
            {
                adapter
                    .uninstall(ctx, std::slice::from_ref(&candidate.executable))
                    .map_err(service_failure)?;
            }
        }
        Ok(None) => {}
        Err(error) => return Err(service_failure(error)),
    }
    Ok(adapter
        .terminate_runtime(&candidate, Duration::from_secs(5))
        .unwrap_or(0))
}

pub(super) fn reload_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let installed = records::read_installed(ctx).map_err(lifecycle_failure)?;
    let install_root = Path::new(&ctx.install_dir);
    if installed.is_none() && !lexists(install_root) {
        return Err(CommandError::not_installed());
    }
    if records::status(ctx).map_err(lifecycle_failure)?.is_some() {
        return Err(CommandError::recovery_required(
            "complete payload recovery before reloading",
        ));
    }
    let control = generation::require_selected_context(ctx).map_err(lifecycle_failure)?;
    let committed = payload_identity::committed_payload(Path::new(&control.executable))
        .ok_or_else(|| CommandError::lifecycle("installed control-plane identity is invalid"))?;
    let before = deployment::read_runtime(ctx)
        .and_then(|runtime| runtime.get("pid").and_then(Value::as_i64))
        .filter(|pid| *pid > 0);
    let adapter = native::adapter();
    if let Err(error) = adapter.install(&control) {
        let _ = adapter.install(&control);
        return Err(service_failure(error));
    }
    let runtime = match before {
        Some(old_pid) => deployment::wait_for_serving_replacement(
            ctx,
            &control,
            &expected_identity(&committed),
            &deployment::read_runtime,
            Duration::from_secs_f64(options.timeout_seconds),
            old_pid,
        ),
        None => deployment::wait_for_serving_runtime(
            ctx,
            &control,
            &expected_identity(&committed),
            &deployment::read_runtime,
            Duration::from_secs_f64(options.timeout_seconds),
        ),
    }
    .map_err(CommandError::lifecycle)?;
    let new_pid = runtime
        .get("pid")
        .and_then(Value::as_i64)
        .filter(|pid| *pid > 0)
        .ok_or_else(|| CommandError::lifecycle("reload did not report a listener process"))?;
    match before {
        Some(old_pid) if old_pid != new_pid => {
            Ok(json!({"state": "reloaded", "old_pid": old_pid, "new_pid": new_pid}))
        }
        _ => Ok(json!({"state": "started", "new_pid": new_pid})),
    }
}

pub(super) fn recover_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let _ = options;
    let Some(state) = records::status(ctx).map_err(lifecycle_failure)? else {
        records::remove_stale_journal_temporaries(ctx).map_err(lifecycle_failure)?;
        return Ok(json!({"state": "not_required"}));
    };
    if state.get("state").and_then(Value::as_str) == Some("invalid") {
        return Err(CommandError::recovery_state(
            "payload transaction evidence is invalid; preserve it for diagnosis",
        ));
    }
    let journal = records::read_journal(ctx)
        .map_err(|error| CommandError::recovery_state(error_detail(&error)))?;
    let stopped = match journal.get("state").and_then(Value::as_str) {
        Some("materialized" | "activated" | "recovery_required") => {
            stop_candidate_for_recovery(ctx, &journal)?
        }
        _ => 0,
    };
    let previous_generation = journal
        .get("previous_generation")
        .and_then(Value::as_str)
        .map(str::to_string);
    let result = transaction_completion::recover(ctx).map_err(lifecycle_failure)?;
    let mut evidence = result.as_object().cloned().unwrap_or_default();
    if result.get("state").and_then(Value::as_str) == Some("rolled_back")
        && let Some(previous_generation) = previous_generation
    {
        let restored = generation::context(ctx, &previous_generation).map_err(lifecycle_failure)?;
        let identity = payload_identity::committed_payload(Path::new(&restored.executable))
            .ok_or_else(|| CommandError::lifecycle("restored generation identity is invalid"))?;
        let adapter = native::adapter();
        adapter.install(&restored).map_err(service_failure)?;
        deployment::wait_for_serving_runtime(
            ctx,
            &restored,
            &expected_identity(&identity),
            &deployment::read_runtime,
            Duration::from_secs_f64(options.timeout_seconds),
        )
        .map_err(CommandError::lifecycle)?;
        evidence.insert("service_restored".into(), Value::Bool(true));
    }
    if stopped > 0 {
        evidence.insert("stopped".into(), json!(stopped));
        evidence.insert("command_removed".into(), Value::Bool(false));
    }
    Ok(Value::Object(evidence))
}

pub(super) fn rollback_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let to_release = options.to_release.as_deref().unwrap_or("");
    records::version_key(to_release)
        .map_err(|_| CommandError::rollback_state("requested rollback release is invalid"))?;
    if records::status(ctx).map_err(lifecycle_failure)?.is_some() {
        return Err(CommandError::recovery_required(
            "complete payload recovery before rollback",
        ));
    }
    let installed = records::read_installed(ctx)
        .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
    if let Some(installed) = &installed {
        let installed_version = records::require_version(installed)
            .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
        if installed_version == to_release {
            return Ok(json!({"state": "unchanged", "release": to_release}));
        }
    }
    let retained = status::load_retained_or_none(ctx)
        .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
    let Some((from_release, to)) = retained else {
        return Ok(
            json!({"state": "unavailable", "detail": "no verified predecessor is retained"}),
        );
    };
    if to != to_release {
        return Err(CommandError::rollback_state(format!(
            "requested release {to_release} is not the verified predecessor"
        )));
    }
    let successor = generation::require_selected_context(ctx).map_err(lifecycle_failure)?;
    let successor_identity = payload_identity::committed_payload(Path::new(&successor.executable))
        .ok_or_else(|| {
            CommandError::rollback_state("retained rollback successor identity is invalid")
        })?;
    let observed = deployment::read_runtime(ctx).ok_or_else(|| {
        CommandError::rollback_state("rollback requires a verified running successor")
    })?;
    if !runtime_matches_identity(Some(&observed), &successor_identity)
        || !deployment::runtime_process_matches(&observed, &successor.executable)
    {
        return Err(CommandError::rollback_state(
            "rollback requires a verified running successor",
        ));
    }
    let selection = generation::read(ctx)
        .map_err(lifecycle_failure)?
        .ok_or_else(|| CommandError::rollback_state("retained rollback selection is invalid"))?;
    let predecessor = selection
        .predecessor
        .clone()
        .ok_or_else(|| CommandError::rollback_state("retained rollback selection is invalid"))?;
    let mut transaction = retained::begin_retained(ctx, &predecessor)
        .map_err(|error| CommandError::rollback_state(error_detail(&error)))?;
    let runtime = deployment::install(
        ctx,
        &mut transaction,
        native::adapter().as_ref(),
        &deployment::read_runtime,
        Duration::from_secs_f64(options.timeout_seconds),
        Some(&successor),
        Some(&expected_identity(&successor_identity)),
    )
    .map_err(CommandError::lifecycle)?;
    Ok(json!({
        "state": "rolled_back",
        "from_release": from_release,
        "to_release": to,
        "runtime": runtime,
    }))
}

pub(super) fn uninstall_command(
    ctx: &context::InstallationContext,
    options: &Options,
) -> Result<Value, CommandError> {
    let pending = records::status(ctx).map_err(lifecycle_failure)?;
    if let Some(value) = &pending {
        if value.get("state").and_then(Value::as_str) == Some("invalid") {
            return Err(CommandError::recovery_state(
                "payload transaction evidence is invalid; preserve it for diagnosis",
            ));
        }
        return Err(CommandError::recovery_required(
            "complete payload recovery before uninstalling",
        ));
    }
    let installed = records::read_installed(ctx).map_err(lifecycle_failure)?;
    let command_path = command_path_for(ctx, installed.as_ref())?;
    let control_ctx = generation::selected_context(ctx).map_err(lifecycle_failure)?;
    let command_state = if let Some(control) = &control_ctx {
        lifecycle_command::status(&command_path, Path::new(&control.executable))
            .map_err(lifecycle_failure)?
    } else {
        lifecycle_command::status_without_payload(&command_path).map_err(lifecycle_failure)?
    };
    let adapter = native::adapter();
    let service_state = adapter
        .status(ctx)
        .unwrap_or_else(|_| "unknown".to_string());
    let owned = generation::owned_contexts(ctx).map_err(lifecycle_failure)?;
    let install_root = Path::new(&ctx.install_dir);
    let absent = installed.is_none()
        && !lexists(install_root)
        && service_state == "absent"
        && command_state.get("state").and_then(Value::as_str) == Some("absent");
    if absent {
        return Ok(json!({"state": "not_installed", "stopped": 0, "command_removed": false}));
    }
    let executables: Vec<String> = owned.iter().map(|entry| entry.executable.clone()).collect();
    adapter
        .uninstall(ctx, &executables)
        .map_err(service_failure)?;
    let observed = adapter.status(ctx).map_err(service_failure)?;
    if observed != "absent" {
        return Err(CommandError::lifecycle(format!(
            "watchdog service remains {observed}"
        )));
    }
    let mut stopped = 0;
    for entry in &owned {
        stopped += adapter
            .terminate_runtime(entry, Duration::from_secs(5))
            .unwrap_or(0);
    }
    let command_removed = if let Some(control) = &control_ctx {
        lifecycle_command::remove(&command_path, Path::new(&control.executable))
            .map_err(lifecycle_failure)?
    } else {
        lifecycle_command::status_without_payload(&command_path).map_err(lifecycle_failure)?;
        if lexists(&command_path) {
            return Err(CommandError::lifecycle("command path changed ownership"));
        }
        false
    };
    if options.purge {
        purge::purge(ctx).map_err(lifecycle_failure)?;
    }
    Ok(json!({
        "state": if options.purge { "purged" } else { "uninstalled" },
        "stopped": stopped,
        "command_removed": command_removed,
    }))
}
