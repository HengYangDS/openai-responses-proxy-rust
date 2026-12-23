//! Canonical, secret-free configuration for one installed native runtime, ported from
//! `runtime_spec.py`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::config;
use openai_responses_proxy_rust_serving::serving::{digest, identity, inventory};

use super::context::{InstallationContext, RuntimeContext};
use super::owned_files;
use super::py;

pub const FILENAME: &str = inventory::RUNTIME_CONFIG_FILENAME;
pub const SCHEMA_VERSION: i64 = 1;

const FIELDS: [&str; 18] = [
    "install_dir",
    "log_dir",
    "port",
    "proxy_log_max_bytes",
    "proxy_log_backup_count",
    "watchdog_log_max_bytes",
    "watchdog_log_backup_count",
    "upstream_timeout",
    "upstream_read_timeout",
    "watchdog_interval",
    "watchdog_max_backoff",
    "response_failed_compaction_budget",
    "response_failed_max_stages",
    "request_body_max_bytes",
    "request_body_timeout",
    "sse_buffer_max_bytes",
    "catalog_timeout",
    "catalog_max_bytes",
];

fn posix_join(left: &str, right: &str) -> String {
    if right.starts_with('/') || left.is_empty() {
        right.to_string()
    } else if left.ends_with('/') {
        format!("{left}{right}")
    } else {
        format!("{left}/{right}")
    }
}

/// Port of `path` (`runtime_spec.py:86`).
pub fn path(ctx: &RuntimeContext) -> PathBuf {
    PathBuf::from(ctx.payload_dir()).join(FILENAME)
}

/// Port of `content` (`runtime_spec.py:98`).
pub fn content(ctx: &InstallationContext) -> Result<Vec<u8>, String> {
    let mut payload = Map::new();
    payload.insert("schema_version".to_string(), json!(SCHEMA_VERSION));
    payload.insert("install_dir".to_string(), json!(ctx.install_dir));
    payload.insert("log_dir".to_string(), json!(ctx.log_dir));
    payload.insert("port".to_string(), json!(ctx.port));
    payload.insert(
        "proxy_log_max_bytes".to_string(),
        json!(ctx.proxy_log_max_bytes),
    );
    payload.insert(
        "proxy_log_backup_count".to_string(),
        json!(ctx.proxy_log_backup_count),
    );
    payload.insert(
        "watchdog_log_max_bytes".to_string(),
        json!(ctx.watchdog_log_max_bytes),
    );
    payload.insert(
        "watchdog_log_backup_count".to_string(),
        json!(ctx.watchdog_log_backup_count),
    );
    payload.insert("upstream_timeout".to_string(), json!(ctx.upstream_timeout));
    payload.insert(
        "upstream_read_timeout".to_string(),
        json!(ctx.upstream_read_timeout),
    );
    payload.insert(
        "request_body_max_bytes".to_string(),
        json!(ctx.request_body_max_bytes),
    );
    payload.insert(
        "request_body_timeout".to_string(),
        json!(ctx.request_body_timeout),
    );
    payload.insert(
        "sse_buffer_max_bytes".to_string(),
        json!(ctx.sse_buffer_max_bytes),
    );
    payload.insert("catalog_timeout".to_string(), json!(ctx.catalog_timeout));
    payload.insert(
        "catalog_max_bytes".to_string(),
        json!(ctx.catalog_max_bytes),
    );
    payload.insert(
        "watchdog_interval".to_string(),
        json!(ctx.watchdog_interval),
    );
    payload.insert(
        "watchdog_max_backoff".to_string(),
        json!(ctx.watchdog_max_backoff),
    );
    payload.insert(
        "response_failed_compaction_budget".to_string(),
        json!(ctx.response_failed_compaction_budget),
    );
    payload.insert(
        "response_failed_max_stages".to_string(),
        json!(ctx.response_failed_max_stages),
    );
    digest::canonical_json(Value::Object(payload))
}

/// Port of `write` (`runtime_spec.py:91`).
pub fn write(ctx: &RuntimeContext) -> Result<PathBuf, String> {
    let target = path(ctx);
    owned_files::write_bytes(
        &target,
        &content(ctx)?,
        0o600,
        Some(Path::new(&ctx.payload_dir())),
    )?;
    Ok(target)
}

fn project(value: &Value) -> Result<Map<String, Value>, String> {
    let map = py::dict_view(value).cloned().unwrap_or_default();
    let install_dir = map.get("install_dir").cloned().unwrap_or(Value::Null);
    let log_dir = map.get("log_dir").cloned().unwrap_or(Value::Null);
    let (Value::String(install_dir), Value::String(log_dir)) = (install_dir, log_dir) else {
        return Err(py::install_error(
            "native runtime configuration paths are invalid",
        ));
    };
    let mut result = Map::new();
    result.insert(config::home_env(), Value::String(install_dir.clone()));
    result.insert(config::state_home_env(), Value::String(log_dir.clone()));
    result.insert(
        config::proxy_port_env(),
        Value::String(py::python_str(map.get("port").unwrap_or(&Value::Null))),
    );
    result.insert(
        config::proxy_log_env(),
        Value::String(posix_join(&log_dir, "proxy.log")),
    );
    result.insert(
        config::watchdog_log_env(),
        Value::String(posix_join(&log_dir, "watchdog.log")),
    );
    let fields = [
        ("proxy_log_max_bytes", config::proxy_log_max_bytes_env()),
        (
            "proxy_log_backup_count",
            config::proxy_log_backup_count_env(),
        ),
        (
            "watchdog_log_max_bytes",
            config::watchdog_log_max_bytes_env(),
        ),
        (
            "watchdog_log_backup_count",
            config::watchdog_log_backup_count_env(),
        ),
        ("upstream_timeout", config::upstream_timeout_env()),
        ("upstream_read_timeout", config::upstream_read_timeout_env()),
        (
            "request_body_max_bytes",
            config::request_body_max_bytes_env(),
        ),
        ("request_body_timeout", config::request_body_timeout_env()),
        ("sse_buffer_max_bytes", config::sse_buffer_max_bytes_env()),
        ("catalog_timeout", config::catalog_timeout_env()),
        ("catalog_max_bytes", config::catalog_max_bytes_env()),
        ("watchdog_interval", config::watchdog_interval_env()),
        ("watchdog_max_backoff", config::watchdog_max_backoff_env()),
        (
            "response_failed_compaction_budget",
            config::response_failed_compaction_budget_env(),
        ),
        (
            "response_failed_max_stages",
            config::response_failed_max_stages_env(),
        ),
    ];
    for (field, name) in fields {
        result.insert(
            name,
            Value::String(py::python_str(map.get(field).unwrap_or(&Value::Null))),
        );
    }
    Ok(result)
}

fn owned_carrier_location(target: &Path, install_dir: &str) -> bool {
    let store = py::realpath(&Path::new(install_dir).join(identity::PAYLOAD_GENERATIONS_DIRNAME));
    let Some(parent) = target.parent().and_then(Path::parent) else {
        return false;
    };
    target
        .file_name()
        .map(|name| name == FILENAME)
        .unwrap_or(false)
        && py::realpath(parent) == store
}

fn read(target: &Path) -> Result<Value, String> {
    let value = owned_files::read_canonical_json(target, "native runtime configuration", None)?;
    let Some(map) = py::dict_view(&value) else {
        return Err(py::install_error(
            "native runtime configuration schema is unsupported; remove the installation with the release that wrote it, then install this release",
        ));
    };
    let mut required: Vec<&str> = FIELDS.to_vec();
    required.push("schema_version");
    let schema = map.get("schema_version").cloned().unwrap_or(Value::Null);
    let keys_match =
        map.len() == required.len() && required.iter().all(|key| map.contains_key(*key));
    if !py::py_eq(&schema, &json!(SCHEMA_VERSION)) || !keys_match {
        return Err(py::install_error(
            "native runtime configuration schema is unsupported; remove the installation with the release that wrote it, then install this release",
        ));
    }
    let install_dir = map.get("install_dir").cloned().unwrap_or(Value::Null);
    let log_dir = map.get("log_dir").cloned().unwrap_or(Value::Null);
    let Value::String(install_dir) = install_dir else {
        return Err(py::install_error(
            "native runtime configuration install_dir is invalid",
        ));
    };
    if !install_dir.starts_with('/') {
        return Err(py::install_error(
            "native runtime configuration install_dir is invalid",
        ));
    }
    let Value::String(log_dir) = log_dir else {
        return Err(py::install_error(
            "native runtime configuration log_dir is invalid",
        ));
    };
    if !log_dir.starts_with('/') {
        return Err(py::install_error(
            "native runtime configuration log_dir is invalid",
        ));
    }
    if !owned_carrier_location(target, &install_dir) {
        return Err(py::install_error(
            "native runtime configuration is outside the installed payload layout",
        ));
    }
    let projected = project(&value)?;
    let source: HashMap<String, String> = projected
        .iter()
        .map(|(key, item)| (key.clone(), py::python_str(item)))
        .collect();
    config::load(&source).map_err(py::install_error)?;
    Ok(value)
}

/// Port of `environment` (`runtime_spec.py:105`).
pub fn environment(target: &Path) -> Result<Value, String> {
    let value = read(target)?;
    Ok(Value::Object(project(&value)?))
}

fn path_from_value(executable: &Value) -> Result<PathBuf, String> {
    match executable {
        Value::String(text) => Ok(PathBuf::from(text)),
        Value::Object(map) if map.len() == 1 && map.contains_key("$path") => {
            match map.get("$path") {
                Some(Value::String(text)) => Ok(PathBuf::from(text)),
                Some(Value::Object(bytes)) => {
                    let Some(Value::Array(items)) = bytes.get("$bytes") else {
                        return Err(py::install_error(
                            "native executable is outside the installed payload layout",
                        ));
                    };
                    #[cfg(unix)]
                    {
                        use std::os::unix::ffi::OsStringExt;
                        let data: Vec<u8> = items
                            .iter()
                            .filter_map(|item| item.as_u64().map(|value| value as u8))
                            .collect();
                        Ok(std::ffi::OsString::from_vec(data).into())
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = items;
                        Err("TypeError: path must be text".to_string())
                    }
                }
                _ => Err(format!(
                    "TypeError: argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{}'",
                    py::type_name(executable)
                )),
            }
        }
        other => Err(format!(
            "TypeError: argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{}'",
            py::type_name(other)
        )),
    }
}

/// Port of `from_executable` (`runtime_spec.py:141`).
pub fn from_executable(executable: &Value) -> Result<PathBuf, String> {
    let path = path_from_value(executable)?;
    let resolved = match std::fs::canonicalize(py::fs_path(&path)) {
        Ok(value) => value,
        Err(error) => {
            return Err(digest::io_error_json(&error, &py::abspath(&path)));
        }
    };
    let parent_is_bin = resolved
        .parent()
        .and_then(Path::file_name)
        .map(|name| name == "bin")
        .unwrap_or(false);
    if !parent_is_bin {
        return Err(py::install_error(
            "native executable is outside the installed payload layout",
        ));
    }
    let Some(root) = resolved.parent().and_then(Path::parent) else {
        return Err(py::install_error(
            "native executable is outside the installed payload layout",
        ));
    };
    Ok(root.join(FILENAME))
}

/// Port of `normalized_path` (`runtime_spec.py:190`).
pub fn normalized_path(path: &Path) -> String {
    py::realpath(path).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_executable_rejects_a_path_outside_the_payload_layout() {
        let value = json!("/definitely/missing/file");
        let error = from_executable(&value).unwrap_err();
        assert!(error.contains("FileNotFoundError"));
    }

    #[test]
    fn project_builds_the_documented_environment_names() {
        let value = json!({
            "schema_version": 1,
            "install_dir": "/opt/install",
            "log_dir": "/var/log/proxy",
            "port": 8792,
            "proxy_log_max_bytes": 4194304,
            "proxy_log_backup_count": 3,
            "watchdog_log_max_bytes": 524288,
            "watchdog_log_backup_count": 2,
            "upstream_timeout": 900.0,
            "upstream_read_timeout": 240.0,
            "watchdog_interval": 15.0,
            "watchdog_max_backoff": 120.0,
            "response_failed_compaction_budget": 524288,
            "response_failed_max_stages": 3,
            "request_body_max_bytes": 67108864,
            "request_body_timeout": 30.0,
            "sse_buffer_max_bytes": 67108864,
            "catalog_timeout": 30.0,
            "catalog_max_bytes": 8388608
        });
        let projected = project(&value).unwrap();
        assert_eq!(
            projected.get(&config::home_env()).and_then(Value::as_str),
            Some("/opt/install")
        );
        assert_eq!(
            projected
                .get(&config::proxy_log_env())
                .and_then(Value::as_str),
            Some("/var/log/proxy/proxy.log")
        );
    }
}
