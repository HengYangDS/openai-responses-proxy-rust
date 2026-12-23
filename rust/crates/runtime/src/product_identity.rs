//! Product identity helpers, ported from `product_identity.py`.

use super::identity::{DISPLAY_NAME, ENVIRONMENT_PREFIX, RELEASE_PLATFORMS};

/// Port of `environment_name` (`product_identity.py:23`).
pub fn environment_name(suffix: String) -> Result<String, String> {
    Ok(format!("{ENVIRONMENT_PREFIX}_{suffix}"))
}

/// Port of `native_release_platform` (`product_identity.py:28`).
pub fn native_release_platform(system: String, machine: String) -> Result<String, String> {
    let platform_id = match (system.as_str(), machine.as_str()) {
        ("Darwin", "arm64") => "macos-arm64",
        ("Linux", "x86_64") => "linux-x86_64",
        _ => {
            return Err(format!(
                "ValueError: unsupported native release platform: {system}-{machine}"
            ));
        }
    };
    if !RELEASE_PLATFORMS.contains(&platform_id) {
        return Err(
            "ValueError: native release platform is absent from the release inventory".to_string(),
        );
    }
    Ok(platform_id.to_string())
}

/// Port of `release_title` (`product_identity.py:40`).
pub fn release_title(tag: String) -> Result<String, String> {
    Ok(format!("{DISPLAY_NAME} {tag}"))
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
            "ValueError: unsupported native release platform: Windows-AMD64"
        );
    }
}
