//! Canonical, secret-free configuration for one installed native runtime.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::config;
use openai_responses_proxy_rust_runtime::errors;
use openai_responses_proxy_rust_serving::serving::{digest, identity, inventory};

use super::context::{InstallationContext, RuntimeContext};
use super::encoded;
use super::owned_files;

/// The runtime configuration file name.
pub const FILENAME: &str = inventory::RUNTIME_CONFIG_FILENAME;
/// The runtime configuration schema version.
pub const SCHEMA_VERSION: i64 = 1;

fn schema_fields() -> Vec<&'static str> {
    config::ENVIRONMENT_KEYS
        .iter()
        .filter(|(_, _, value)| {
            matches!(
                value,
                config::EnvironmentValue::InstallDir
                    | config::EnvironmentValue::LogDir
                    | config::EnvironmentValue::Port
                    | config::EnvironmentValue::Setting
            )
        })
        .map(|(field, _, _)| *field)
        .collect()
}

/// The runtime configuration path for a runtime context.
#[must_use]
pub fn path(ctx: &RuntimeContext) -> PathBuf {
    PathBuf::from(ctx.payload_dir()).join(FILENAME)
}

/// The canonical runtime configuration bytes for an installation.
pub fn content(ctx: &InstallationContext) -> errors::Result<Vec<u8>> {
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

/// Write the runtime configuration for a runtime context with mode 0600 and return its path.
pub fn write(ctx: &RuntimeContext) -> errors::Result<PathBuf> {
    let target = path(ctx);
    owned_files::write_bytes(
        &target,
        &content(ctx)?,
        0o600,
        Some(Path::new(&ctx.payload_dir())),
    )?;
    Ok(target)
}

fn project(value: &Value) -> errors::Result<Map<String, Value>> {
    let map = encoded::dict_view(value).cloned().unwrap_or_default();
    let install_dir = map.get("install_dir").cloned().unwrap_or(Value::Null);
    let log_dir = map.get("log_dir").cloned().unwrap_or(Value::Null);
    let (Value::String(install_dir), Value::String(log_dir)) = (install_dir, log_dir) else {
        return Err(encoded::install_error(
            "native runtime configuration paths are invalid",
        ));
    };
    let mut result = Map::new();
    for (field, _, source) in config::ENVIRONMENT_KEYS {
        let value = match source {
            config::EnvironmentValue::InstallDir => Value::String(install_dir.clone()),
            config::EnvironmentValue::LogDir => Value::String(log_dir.clone()),
            config::EnvironmentValue::Port => {
                Value::String(encoded::value_text(map.get(field).unwrap_or(&Value::Null)))
            }
            config::EnvironmentValue::ProxyLog => {
                Value::String(config::posix_join(&log_dir, "proxy.log"))
            }
            config::EnvironmentValue::WatchdogLog => {
                Value::String(config::posix_join(&log_dir, "watchdog.log"))
            }
            config::EnvironmentValue::Setting => {
                Value::String(encoded::value_text(map.get(field).unwrap_or(&Value::Null)))
            }
            _ => {
                return Err(encoded::install_error(
                    "native runtime configuration value source is unsupported",
                ));
            }
        };
        result.insert(config::environment_key(field), value);
    }
    Ok(result)
}

fn owned_carrier_location(target: &Path, install_dir: &str) -> bool {
    let store =
        encoded::realpath(&Path::new(install_dir).join(identity::PAYLOAD_GENERATIONS_DIRNAME));
    let Some(parent) = target.parent().and_then(Path::parent) else {
        return false;
    };
    target
        .file_name()
        .map(|name| name == FILENAME)
        .unwrap_or(false)
        && encoded::realpath(parent) == store
}

fn read(target: &Path) -> errors::Result<Value> {
    let value = owned_files::read_canonical_json(target, "native runtime configuration", None)?;
    let Some(map) = encoded::dict_view(&value) else {
        return Err(encoded::install_error(
            "native runtime configuration schema is unsupported; remove the installation with the release that wrote it, then install this release",
        ));
    };
    let mut required = schema_fields();
    required.push("schema_version");
    let schema = map.get("schema_version").cloned().unwrap_or(Value::Null);
    let keys_match =
        map.len() == required.len() && required.iter().all(|key| map.contains_key(*key));
    if !encoded::value_eq(&schema, &json!(SCHEMA_VERSION)) || !keys_match {
        return Err(encoded::install_error(
            "native runtime configuration schema is unsupported; remove the installation with the release that wrote it, then install this release",
        ));
    }
    let install_dir = map.get("install_dir").cloned().unwrap_or(Value::Null);
    let log_dir = map.get("log_dir").cloned().unwrap_or(Value::Null);
    let Value::String(install_dir) = install_dir else {
        return Err(encoded::install_error(
            "native runtime configuration install_dir is invalid",
        ));
    };
    if !install_dir.starts_with('/') {
        return Err(encoded::install_error(
            "native runtime configuration install_dir is invalid",
        ));
    }
    let Value::String(log_dir) = log_dir else {
        return Err(encoded::install_error(
            "native runtime configuration log_dir is invalid",
        ));
    };
    if !log_dir.starts_with('/') {
        return Err(encoded::install_error(
            "native runtime configuration log_dir is invalid",
        ));
    }
    if !owned_carrier_location(target, &install_dir) {
        return Err(encoded::install_error(
            "native runtime configuration is outside the installed payload layout",
        ));
    }
    let projected = project(&value)?;
    let source: HashMap<String, String> = projected
        .iter()
        .map(|(key, item)| (key.clone(), encoded::value_text(item)))
        .collect();
    config::load(&source).map_err(|error| encoded::install_error(error.to_string()))?;
    Ok(value)
}

/// The runtime configuration at `target` projected as environment variables.
pub fn environment(target: &Path) -> errors::Result<Value> {
    let value = read(target)?;
    Ok(Value::Object(project(&value)?))
}

fn path_from_value(executable: &Value) -> errors::Result<PathBuf> {
    match executable {
        Value::String(text) => Ok(PathBuf::from(text)),
        Value::Object(map) if map.len() == 1 && map.contains_key("$path") => {
            match map.get("$path") {
                Some(Value::String(text)) => Ok(PathBuf::from(text)),
                Some(Value::Object(bytes)) => {
                    let marker = Value::Object(bytes.clone());
                    let data =
                        openai_responses_proxy_rust_runtime::json_value::bytes_from_value(&marker)
                            .ok_or_else(|| {
                                encoded::install_error(
                                    "native executable is outside the installed payload layout",
                                )
                            })?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::ffi::OsStringExt;
                        Ok(std::ffi::OsString::from_vec(data).into())
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = data;
                        Err(errors::labelled(errors::INVALID_TYPE, "path must be text"))
                    }
                }
                _ => Err(errors::labelled(
                    errors::INVALID_TYPE,
                    &format!(
                        "expected a string or path-like value, got a value of type '{}'",
                        encoded::type_name(executable)
                    ),
                )),
            }
        }
        other => Err(errors::labelled(
            errors::INVALID_TYPE,
            &format!(
                "expected a string or path-like value, got a value of type '{}'",
                encoded::type_name(other)
            ),
        )),
    }
}

/// Validate an executable path under the installed payload layout and return the runtime configuration path for it.
pub fn from_executable(executable: &Value) -> errors::Result<PathBuf> {
    let path = path_from_value(executable)?;
    let resolved = match std::fs::canonicalize(encoded::fs_path(&path)) {
        Ok(value) => value,
        Err(error) => {
            return Err(digest::io_error_json(&error, &encoded::abspath(&path)));
        }
    };
    let parent_is_bin = resolved
        .parent()
        .and_then(Path::file_name)
        .map(|name| name == "bin")
        .unwrap_or(false);
    if !parent_is_bin {
        return Err(encoded::install_error(
            "native executable is outside the installed payload layout",
        ));
    }
    let Some(root) = resolved.parent().and_then(Path::parent) else {
        return Err(encoded::install_error(
            "native executable is outside the installed payload layout",
        ));
    };
    Ok(root.join(FILENAME))
}

/// The canonical path text of `path`, resolving symlinks when possible.
#[must_use]
pub fn normalized_path(path: &Path) -> String {
    encoded::realpath(path).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_executable_rejects_a_path_outside_the_payload_layout() {
        let value = json!("/definitely/missing/file");
        let error = from_executable(&value).unwrap_err();
        assert!(error.to_string().contains("\"IoError\""));
    }

    #[test]
    fn path_from_value_decodes_byte_paths_and_refuses_malformed_markers() {
        let encoded = json!({"$path": {"$bytes": [47, 98, 105, 110, 47, 114, 117, 110]}});
        assert_eq!(
            path_from_value(&encoded).unwrap(),
            PathBuf::from("/bin/run")
        );
        assert_eq!(
            path_from_value(&json!({"$path": "/bin/run"})).unwrap(),
            PathBuf::from("/bin/run")
        );
        for bad in [
            json!({"$path": {"$bytes": [256]}}),
            json!({"$path": {"$bytes": [-1]}}),
            json!({"$path": {"$bytes": [1.5]}}),
            json!({"$path": {"$bytes": ["47"]}}),
            json!({"$path": {"$bytes": [47], "extra": true}}),
            json!({"$path": {"$bytes": "abc"}}),
            json!({"$path": {"other": [47]}}),
        ] {
            let error = path_from_value(&bad).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("native executable is outside the installed payload layout"),
                "accepted {bad}: {error}"
            );
        }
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
            "request_body_max_bytes": 16777216,
            "request_body_timeout": 30.0,
            "sse_buffer_max_bytes": 67108864,
            "catalog_timeout": 30.0,
            "catalog_max_bytes": 8388608
        });
        let projected = project(&value).unwrap();
        assert_eq!(
            projected
                .get(&config::environment_key("install_dir"))
                .and_then(Value::as_str),
            Some("/opt/install")
        );
        assert_eq!(
            projected
                .get(&config::environment_key("proxy_log"))
                .and_then(Value::as_str),
            Some("/var/log/proxy/proxy.log")
        );
        let port = projected
            .get(&config::environment_key("port"))
            .and_then(Value::as_str);
        assert_eq!(port, Some("8792"));
        let timeout = projected
            .get(&config::environment_key("upstream_timeout"))
            .and_then(Value::as_str);
        assert_eq!(timeout, Some("900.0"));
        let stages = projected
            .get(&config::environment_key("response_failed_max_stages"))
            .and_then(Value::as_str);
        assert_eq!(stages, Some("3"));
        assert_eq!(projected.len(), config::ENVIRONMENT_KEYS.len());
    }

    #[test]
    fn content_round_trips_through_read_and_environment() {
        let root = std::env::temp_dir().join(format!("orpr-rs-{}", encoded::uuid_hex32()));
        let install_dir = root.join("install");
        let log_dir = root.join("logs");
        let generation = install_dir
            .join(identity::PAYLOAD_GENERATIONS_DIRNAME)
            .join("gen1");
        let executable = generation.join("bin/openai-responses-proxy-rust");
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        let context = InstallationContext {
            install_dir: install_dir.to_string_lossy().into_owned(),
            command: root.join("bin/proxy").to_string_lossy().into_owned(),
            log_dir: log_dir.to_string_lossy().into_owned(),
            user_home: root.join("home").to_string_lossy().into_owned(),
            port: 18793,
            proxy_log_max_bytes: 4194304,
            proxy_log_backup_count: 3,
            watchdog_log_max_bytes: 524288,
            watchdog_log_backup_count: 2,
            upstream_timeout: 900.0,
            upstream_read_timeout: 240.0,
            request_body_max_bytes: 16777216,
            request_body_timeout: 30.0,
            sse_buffer_max_bytes: 67108864,
            catalog_timeout: 30.0,
            catalog_max_bytes: 8388608,
            watchdog_interval: 15.0,
            watchdog_max_backoff: 120.0,
            response_failed_compaction_budget: 524288,
            response_failed_max_stages: 3,
        };
        let runtime = context.for_executable(executable.to_string_lossy().into_owned());
        let target = path(&runtime);
        std::fs::write(&target, content(&context).unwrap()).unwrap();
        let value = read(&target).unwrap();
        assert_eq!(value["install_dir"], json!(context.install_dir));
        assert_eq!(value["log_dir"], json!(context.log_dir));
        let environment = environment(&target).unwrap();
        assert_eq!(
            environment[config::environment_key("install_dir")],
            json!(context.install_dir)
        );
        assert_eq!(
            environment[config::environment_key("log_dir")],
            json!(context.log_dir)
        );
        assert_eq!(environment[config::environment_key("port")], json!("18793"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
