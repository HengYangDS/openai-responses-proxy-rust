use std::fs;
use std::path::Path;

/// The closed set of internal crates each crate may depend on.
const ALLOWED_INTERNAL_DEPENDENCIES: [(&str, &[&str]); 6] = [
    ("runtime", &[]),
    ("protocol", &[]),
    ("relay", &["runtime", "protocol"]),
    ("serving", &["runtime", "relay"]),
    ("lifecycle", &["runtime", "serving"]),
    ("cli", &["runtime", "lifecycle", "serving"]),
];

fn internal_dependencies(manifest: &str) -> Vec<String> {
    let mut dependencies: Vec<String> = manifest
        .lines()
        .skip_while(|line| line.trim() != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, _)| key.trim().strip_prefix("openai-responses-proxy-"))
        .map(str::to_owned)
        .collect();
    dependencies.sort();
    dependencies
}

#[test]
fn crate_dependencies_follow_the_product_direction() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory");
    for (name, allowed) in ALLOWED_INTERNAL_DEPENDENCIES {
        let manifest =
            fs::read_to_string(crates.join(name).join("Cargo.toml")).expect("crate manifest");
        let mut expected: Vec<String> = allowed.iter().map(|name| (*name).to_owned()).collect();
        expected.sort();
        assert_eq!(internal_dependencies(&manifest), expected, "crate {name}");
    }
}
