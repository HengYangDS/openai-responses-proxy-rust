//! Shared runtime primitives and product identity.

pub mod bounded_log;
pub mod config;
pub mod errors;

pub mod identity {
    //! Canonical product identity shared by runtime and release projections.

    /// The product slug used by packages, commands, and service identifiers.
    pub const PRODUCT_SLUG: &str = "openai-responses-proxy-rust";
    /// The human-facing product name.
    pub const DISPLAY_NAME: &str = "OpenAI Responses Proxy Rust";
    /// The public executable name.
    pub const COMMAND_NAME: &str = PRODUCT_SLUG;
    /// The prefix of every product-scoped environment variable.
    pub const ENVIRONMENT_PREFIX: &str = "OPENAI_RESPONSES_PROXY_RUST";
    /// The service identifier of the watchdog.
    pub const SERVICE_ID: &str = "openai-responses-proxy-rust.watchdog";
    /// The release namespace.
    pub const RELEASE_NAMESPACE: &str = "openai-responses-proxy-rust-release";
    /// The principal that publishes releases.
    pub const RELEASE_PRINCIPAL: &str = RELEASE_NAMESPACE;
    /// The platforms that releases support.
    pub const RELEASE_PLATFORMS: &[&str] = &["linux-x86_64", "macos-arm64"];
    /// The product version, inherited from the workspace package version.
    pub const VERSION: &str = env!("CARGO_PKG_VERSION");
}

pub mod json_value;
pub mod loopback;
pub mod product_identity;

#[cfg(test)]
mod tests {
    use super::identity;

    #[test]
    fn workspace_version_matches_version_file() {
        assert_eq!(
            env!("CARGO_PKG_VERSION"),
            include_str!("../../../../VERSION").trim()
        );
    }

    #[test]
    fn identifiers_derive_from_product_slug() {
        assert!(identity::SERVICE_ID.starts_with(identity::PRODUCT_SLUG));
        assert!(identity::RELEASE_NAMESPACE.starts_with(identity::PRODUCT_SLUG));
    }

    #[test]
    fn environment_prefix_derives_from_product_slug() {
        assert_eq!(
            identity::ENVIRONMENT_PREFIX,
            identity::PRODUCT_SLUG.replace('-', "_").to_uppercase()
        );
    }
}
