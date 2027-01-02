//! Product identity helpers.

use super::errors;
use super::identity::{ENVIRONMENT_PREFIX, RELEASE_PLATFORMS};

/// The full environment variable name for a suffix.
pub fn environment_name(suffix: String) -> errors::Result<String> {
    Ok(format!("{ENVIRONMENT_PREFIX}_{suffix}"))
}

/// The release platform id for a `uname` system and machine pair.
pub fn native_release_platform(system: String, machine: String) -> errors::Result<String> {
    let platform_id = match (system.as_str(), machine.as_str()) {
        ("Darwin", "arm64") => "macos-arm64",
        ("Linux", "x86_64") => "linux-x86_64",
        _ => {
            return Err(errors::labelled(
                errors::INVALID_VALUE,
                &format!("unsupported native release platform: {system}-{machine}"),
            ));
        }
    };
    if !RELEASE_PLATFORMS.contains(&platform_id) {
        return Err(errors::labelled(
            errors::INVALID_VALUE,
            "native release platform is absent from the release inventory",
        ));
    }
    Ok(platform_id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_names_keep_the_suffix_verbatim() {
        assert_eq!(
            environment_name("HOME".into()).unwrap(),
            "OPENAI_RESPONSES_PROXY_RUST_HOME"
        );
        assert_eq!(
            environment_name("Hello World".into()).unwrap(),
            "OPENAI_RESPONSES_PROXY_RUST_Hello World"
        );
    }

    #[test]
    fn native_release_platform_accepts_only_the_released_hosts() {
        assert_eq!(
            native_release_platform("Darwin".into(), "arm64".into()).unwrap(),
            "macos-arm64"
        );
        assert_eq!(
            native_release_platform("Linux".into(), "x86_64".into()).unwrap(),
            "linux-x86_64"
        );
        assert_eq!(
            native_release_platform("Windows".into(), "AMD64".into()).unwrap_err(),
            "InvalidValueError: unsupported native release platform: Windows-AMD64"
        );
    }
}
