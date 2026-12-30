use std::fs;
use std::path::Path;

/// The closed set of internal crates each crate may depend on.
const ALLOWED_INTERNAL_DEPENDENCIES: [(&str, &[&str]); 6] = [
    ("runtime", &[]),
    ("protocol", &["runtime"]),
    ("relay", &["runtime", "protocol"]),
    ("serving", &["runtime", "protocol", "relay"]),
    ("lifecycle", &["runtime", "protocol", "serving"]),
    ("cli", &["runtime", "lifecycle", "serving"]),
];

const ROOT_ENTRY_FILES: [&str; 9] = [
    "AGENTS.md",
    "CONTRIBUTING.md",
    "README.md",
    "CHANGELOG.md",
    "LICENSE",
    "VERSION",
    ".editorconfig",
    ".gitattributes",
    ".gitignore",
];

const REQUIRED_DOCS: [&str; 16] = [
    "docs/README.md",
    "docs/architecture/README.md",
    "docs/architecture/product.md",
    "docs/architecture/distribution.md",
    "docs/decisions/README.md",
    "docs/decisions/dr-0001-product-identity-and-release.md",
    "docs/governance/README.md",
    "docs/governance/release-and-change.md",
    "docs/guides/README.md",
    "docs/guides/install.md",
    "docs/guides/client-route.md",
    "docs/reference/README.md",
    "docs/reference/cli.md",
    "docs/reference/artifacts.md",
    "docs/reference/configuration.md",
    "docs/reference/compatibility.md",
];

fn internal_dependencies(manifest: &str) -> Vec<String> {
    let mut dependencies: Vec<String> = manifest
        .lines()
        .skip_while(|line| line.trim() != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter_map(|line| line.split_once('='))
        .filter_map(|(key, _)| key.trim().strip_prefix("openai-responses-proxy-rust-"))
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
    let mut present: Vec<String> = fs::read_dir(crates)
        .expect("crates directory")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    present.sort();
    let mut expected: Vec<String> = ALLOWED_INTERNAL_DEPENDENCIES
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect();
    expected.sort();
    assert_eq!(present, expected, "closed crate set");
    for (name, allowed) in ALLOWED_INTERNAL_DEPENDENCIES {
        let manifest =
            fs::read_to_string(crates.join(name).join("Cargo.toml")).expect("crate manifest");
        let mut expected: Vec<String> = allowed.iter().map(|name| (*name).to_owned()).collect();
        expected.sort();
        assert_eq!(internal_dependencies(&manifest), expected, "crate {name}");
    }
    let cli = fs::read_to_string(crates.join("cli").join("Cargo.toml")).expect("cli manifest");
    assert!(
        cli.contains("name = \"openai-responses-proxy-rust\""),
        "cli binary must use the product command name"
    );
}

#[test]
fn repository_layout_matches_the_declared_baseline() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory");
    let rust = crates.parent().expect("rust workspace");
    let root = rust.parent().expect("repository root");
    for path in ROOT_ENTRY_FILES {
        assert!(root.join(path).is_file(), "missing root entry {path}");
    }
    for path in REQUIRED_DOCS {
        let page = root.join(path);
        assert!(page.is_file(), "missing documentation page {path}");
        let text = fs::read_to_string(&page).expect("documentation page");
        assert!(text.starts_with("---\n"), "{path} needs YAML front matter");
        for key in ["subject:", "role:", "state:", "relations:"] {
            assert!(text.contains(key), "{path} needs {key}");
        }
    }
    for home in [
        "architecture",
        "decisions",
        "governance",
        "guides",
        "reference",
    ] {
        assert!(
            root.join("docs").join(home).is_dir(),
            "missing docs role home {home}"
        );
    }
}
