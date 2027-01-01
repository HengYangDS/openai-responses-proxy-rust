use super::*;

#[test]
fn archive_names_require_product_version_and_platform() {
    assert_eq!(
        parse_archive_name("openai-responses-proxy-rust-0.1.0-macos-arm64.tar.gz").unwrap(),
        ("0.1.0".to_string(), "macos-arm64".to_string())
    );
    for bad in [
        "openai-responses-proxy-0.1.0-macos-arm64.tar.gz",
        "openai-responses-proxy-rust-0.1-macos-arm64.tar.gz",
        "openai-responses-proxy-rust-0.1.0.tar.gz",
    ] {
        assert!(parse_archive_name(bad).is_none(), "{bad}");
    }
}

fn tar_header(name: &str, size: usize, mode: u32, typeflag: u8) -> Vec<u8> {
    let mut header = vec![0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(format!("{mode:07o}\0").as_bytes());
    header[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    header[156] = typeflag;
    header[257..262].copy_from_slice(b"ustar");
    header[262] = 0;
    header[263..265].copy_from_slice(b"00");
    header[148..156].fill(b' ');
    let sum: u64 = header.iter().map(|byte| u64::from(*byte)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    header
}

fn tar_entry(name: &str, content: &[u8], mode: u32, typeflag: u8) -> Vec<u8> {
    let mut out = tar_header(name, content.len(), mode, typeflag);
    out.extend_from_slice(content);
    out.extend(std::iter::repeat_n(0u8, (512 - content.len() % 512) % 512));
    out
}

fn gzip_tar(tar: &[u8]) -> Vec<u8> {
    let gzip = system_tools::posix_tool("gzip").unwrap();
    system_tools::run_bounded(
        &gzip,
        &["-c"],
        Some(tar),
        Duration::from_secs(10),
        "test gzip",
    )
    .unwrap()
    .stdout
}

fn archive_document(content: &[u8]) -> (Map<String, Value>, String) {
    let path = inventory::executable();
    let digest = sha256_bytes(content);
    let mut files = Map::new();
    files.insert(path.clone(), Value::String(digest));
    let mut document = Map::new();
    document.insert("files".to_string(), Value::Object(files));
    (document, path)
}

fn member_name(relative: &str) -> String {
    format!("{}-0.1.0-macos-arm64/{relative}", identity::PRODUCT_SLUG)
}

#[test]
fn archive_files_refuses_traversal_duplicates_and_digest_mismatch() {
    let content = b"#!/bin/sh\nexit 0\n";
    let (document, path) = archive_document(content);
    let prefix = member_name("");
    let prefix = prefix.strip_suffix('/').unwrap().to_string();
    let mut tar = Vec::new();
    tar.extend(tar_entry(
        &format!("{prefix}/../evil"),
        content,
        0o755,
        b'0',
    ));
    tar.extend(vec![0u8; 1024]);
    assert_eq!(
        archive_files(&gzip_tar(&tar), &document, "0.1.0", "macos-arm64").unwrap_err(),
        "release archive contains an invalid member"
    );
    let mut duplicate = Vec::new();
    duplicate.extend(tar_entry(&member_name(&path), content, 0o755, b'0'));
    duplicate.extend(tar_entry(&member_name(&path), content, 0o755, b'0'));
    duplicate.extend(vec![0u8; 1024]);
    assert_eq!(
        archive_files(&gzip_tar(&duplicate), &document, "0.1.0", "macos-arm64").unwrap_err(),
        "release archive contains an invalid member"
    );
    let mut mismatch = Vec::new();
    mismatch.extend(tar_entry(&member_name(&path), b"other", 0o755, b'0'));
    mismatch.extend(vec![0u8; 1024]);
    assert_eq!(
        archive_files(&gzip_tar(&mismatch), &document, "0.1.0", "macos-arm64").unwrap_err(),
        "release archive member digest mismatch"
    );
}

#[test]
fn archive_files_accepts_notices_beside_license() {
    let content = b"#!/bin/sh\nexit 0\n";
    let (mut document, path) = archive_document(content);
    let license = b"MIT\n";
    let notices = b"THIRD-PARTY NOTICES\n";
    let files = document.get_mut("files").unwrap().as_object_mut().unwrap();
    files.insert("LICENSE".to_string(), Value::String(sha256_bytes(license)));
    files.insert(
        "THIRD_PARTY_NOTICES".to_string(),
        Value::String(sha256_bytes(notices)),
    );
    let mut tar = Vec::new();
    tar.extend(tar_entry(&member_name(&path), content, 0o755, b'0'));
    tar.extend(tar_entry(&member_name("LICENSE"), license, 0o644, b'0'));
    tar.extend(tar_entry(
        &member_name("THIRD_PARTY_NOTICES"),
        notices,
        0o644,
        b'0',
    ));
    tar.extend(vec![0u8; 1024]);
    let blobs = archive_files(&gzip_tar(&tar), &document, "0.1.0", "macos-arm64").unwrap();
    let paths: Vec<&str> = blobs.iter().map(|blob| blob.path.as_str()).collect();
    assert_eq!(paths, vec![path.as_str()]);
}

#[test]
fn archive_files_refuses_metadata_mismatch_absence_and_mode() {
    let content = b"#!/bin/sh\nexit 0\n";
    let notices = b"THIRD-PARTY NOTICES\n";
    let build = |tar_notices: Option<(&[u8], u32)>, listed: bool| {
        let (mut document, path) = archive_document(content);
        if listed {
            let files = document.get_mut("files").unwrap().as_object_mut().unwrap();
            files.insert(
                "THIRD_PARTY_NOTICES".to_string(),
                Value::String(sha256_bytes(notices)),
            );
        }
        let mut tar = Vec::new();
        tar.extend(tar_entry(&member_name(&path), content, 0o755, b'0'));
        if let Some((bytes, mode)) = tar_notices {
            tar.extend(tar_entry(
                &member_name("THIRD_PARTY_NOTICES"),
                bytes,
                mode,
                b'0',
            ));
        }
        tar.extend(vec![0u8; 1024]);
        archive_files(&gzip_tar(&tar), &document, "0.1.0", "macos-arm64")
    };
    assert_eq!(
        build(Some((b"other", 0o644)), true).unwrap_err(),
        "release archive member digest mismatch"
    );
    assert_eq!(
        build(None, true).unwrap_err(),
        "release archive inventory is invalid"
    );
    assert_eq!(
        build(Some((notices, 0o755)), true).unwrap_err(),
        "release archive member mode is invalid"
    );
}

#[test]
fn admit_refuses_foreign_platform_and_invalid_signature() {
    let directory = std::env::temp_dir().join(format!("orpr-admit-{}", encoded::uuid_hex32()));
    std::fs::create_dir_all(&directory).unwrap();
    let other = if host_platform().unwrap() == "macos-arm64" {
        "linux-x86_64"
    } else {
        "macos-arm64"
    };
    let foreign = directory.join(format!("{}-0.1.0-{other}.tar.gz", identity::PRODUCT_SLUG));
    std::fs::write(&foreign, b"archive").unwrap();
    assert_eq!(
        admit(&foreign, &directory.join("anchor")).unwrap_err(),
        "release platform does not match this host"
    );
    let platform = host_platform().unwrap();
    let archive = directory.join(format!(
        "{}-0.1.0-{platform}.tar.gz",
        identity::PRODUCT_SLUG
    ));
    std::fs::write(&archive, b"archive").unwrap();
    let anchor = directory.join("anchor");
    std::fs::write(&anchor, b"ssh-ed25519 AAAA test").unwrap();
    std::fs::write(
        directory.join(format!(
            "{}-{platform}.manifest.json",
            identity::PRODUCT_SLUG
        )),
        b"{}",
    )
    .unwrap();
    std::fs::write(directory.join("SHA256SUMS"), b"").unwrap();
    assert!(
        admit(&archive, &anchor)
            .unwrap_err()
            .to_string()
            .contains("checksum signature is unavailable")
    );
    std::fs::write(directory.join("SHA256SUMS.sig"), b"not a signature").unwrap();
    let error = admit(&archive, &anchor).unwrap_err();
    assert!(error.to_string().contains("signature"), "{error}");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn manifest_document_rejects_inconsistent_fields() {
    let archive = format!("{}-0.1.0-macos-arm64.tar.gz", identity::PRODUCT_SLUG);
    let bytes = b"archive";
    let digest = sha256_bytes(bytes);
    let manifest = json!({
        "schema_version": 1,
        "product": identity::PRODUCT_SLUG,
        "version": "0.1.0",
        "platform": "macos-arm64",
        "archive": archive,
        "archive_sha256": digest,
        "files": {inventory::executable(): "a".repeat(64)},
    });
    let encoded = serde_json::to_vec(&manifest).unwrap();
    assert!(manifest_document(&encoded, &archive, bytes, "0.1.0", "macos-arm64").is_ok());
    assert_eq!(
        manifest_document(&encoded, &archive, bytes, "0.1.1", "macos-arm64").unwrap_err(),
        "release platform manifest is inconsistent"
    );
}

#[test]
fn checksum_manifest_rejects_unknown_lines() {
    let good = format!("{}  a.tar.gz\n", "a".repeat(64));
    assert_eq!(parse_checksums(good.as_bytes()).unwrap().len(), 1);
    for bad in [
        "not-a-digest  a.tar.gz".to_string(),
        format!("{}  nested/a.tar.gz", "a".repeat(64)),
        format!("{}  a.tar.gz\n{}  a.tar.gz", "a".repeat(64), "b".repeat(64)),
    ] {
        assert!(parse_checksums(bad.as_bytes()).is_err(), "{bad}");
    }
}

fn write_signing_key(key: &Path) -> String {
    let ssh_keygen = system_tools::posix_tool("ssh-keygen").unwrap();
    let output = system_tools::run_bounded(
        &ssh_keygen,
        &["-q", "-t", "ed25519", "-N", "", "-f", key.to_str().unwrap()],
        None,
        Duration::from_secs(10),
        "test ssh-keygen keygen",
    )
    .unwrap();
    assert!(output.code == 0, "{}", output.stderr_text());
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    public.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sign_checksums(key: &Path, checksums: &Path) {
    let ssh_keygen = system_tools::posix_tool("ssh-keygen").unwrap();
    let output = system_tools::run_bounded(
        &ssh_keygen,
        &[
            "-Y",
            "sign",
            "-f",
            key.to_str().unwrap(),
            "-n",
            identity::RELEASE_NAMESPACE,
            checksums.to_str().unwrap(),
        ],
        None,
        Duration::from_secs(10),
        "test ssh-keygen sign",
    )
    .unwrap();
    assert!(output.code == 0, "{}", output.stderr_text());
}

#[test]
fn admit_accepts_a_signed_archive_and_refuses_an_unauthorized_key() {
    let directory = std::env::temp_dir().join(format!("orpr-admit-ok-{}", encoded::uuid_hex32()));
    std::fs::create_dir_all(&directory).unwrap();
    let platform = host_platform().unwrap();
    let content = b"#!/bin/sh\nexit 0\n";
    let (document, path) = archive_document(content);
    let prefix = format!("{}-0.1.0-{platform}", identity::PRODUCT_SLUG);
    let mut tar = Vec::new();
    tar.extend(tar_entry(&format!("{prefix}/{path}"), content, 0o755, b'0'));
    tar.extend(vec![0u8; 1024]);
    let archive_bytes = gzip_tar(&tar);
    let archive_name = format!("{}-0.1.0-{platform}.tar.gz", identity::PRODUCT_SLUG);
    let manifest_name = format!("{}-{platform}.manifest.json", identity::PRODUCT_SLUG);
    let manifest = json!({
        "schema_version": 1,
        "product": identity::PRODUCT_SLUG,
        "version": "0.1.0",
        "platform": platform,
        "archive": archive_name,
        "archive_sha256": sha256_bytes(&archive_bytes),
        "files": document["files"],
    });
    let archive = directory.join(&archive_name);
    std::fs::write(&archive, &archive_bytes).unwrap();
    let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
    std::fs::write(directory.join(&manifest_name), &manifest_bytes).unwrap();
    let checksums_text = format!(
        "{}  {archive_name}\n{}  {manifest_name}\n",
        sha256_bytes(&archive_bytes),
        sha256_bytes(&manifest_bytes),
    );
    let checksums = directory.join("SHA256SUMS");
    std::fs::write(&checksums, &checksums_text).unwrap();
    let key = directory.join("key");
    let public = write_signing_key(&key);
    let anchor_text = format!(
        "{} namespaces=\"{}\" {public}\n",
        identity::RELEASE_NAMESPACE,
        identity::RELEASE_NAMESPACE
    );
    let anchor = directory.join("allowed-signers");
    std::fs::write(&anchor, &anchor_text).unwrap();
    sign_checksums(&key, &checksums);

    let admitted = admit(&archive, &anchor).unwrap();
    assert_eq!(admitted.version, "0.1.0");
    assert_eq!(admitted.platform, platform);
    assert_eq!(admitted.archive, archive_name);
    assert_eq!(admitted.archive_sha256, sha256_bytes(&archive_bytes));
    assert_eq!(
        admitted.checksum_manifest_sha256,
        sha256_bytes(checksums_text.as_bytes())
    );
    assert_eq!(
        admitted.trust_anchor_sha256,
        sha256_bytes(anchor_text.as_bytes())
    );
    assert_eq!(admitted.serving_files, vec![path]);
    assert_eq!(admitted.files.len(), 1);
    assert_eq!(admitted.files[0].sha256, sha256_bytes(content));
    assert_eq!(admitted.files[0].mode, "100755");

    let stranger = directory.join("stranger");
    write_signing_key(&stranger);
    std::fs::remove_file(checksums.with_extension("sig")).unwrap();
    sign_checksums(&stranger, &checksums);
    let error = admit(&archive, &anchor).unwrap_err();
    assert!(error.to_string().contains("signature"), "{error}");
    let _ = std::fs::remove_dir_all(&directory);
}

mod checksum_properties {
    use super::*;
    use proptest::prelude::*;

    fn hex_digest() -> impl Strategy<Value = String> {
        prop::collection::vec(prop::sample::select(vec!["0", "1", "9", "a", "f"]), 64)
            .prop_map(|parts| parts.concat())
    }

    fn valid_manifest() -> impl Strategy<Value = (String, Vec<(String, String)>)> {
        prop::collection::vec(hex_digest(), 1..4).prop_map(|digests| {
            let entries: Vec<(String, String)> = digests
                .iter()
                .enumerate()
                .map(|(index, digest)| (format!("file{index}.tar.gz"), digest.clone()))
                .collect();
            let text: String = entries
                .iter()
                .map(|(name, digest)| format!("{digest}  {name}\n"))
                .collect();
            (text, entries)
        })
    }

    fn mutated_manifest() -> impl Strategy<Value = Vec<u8>> {
        (
            valid_manifest(),
            any::<prop::sample::Index>(),
            prop::sample::select(vec!["A", "Z", " ", "/", "\n", "g", "-", ""]),
        )
            .prop_map(|((text, _), index, insertion)| {
                let mut bytes = text.into_bytes();
                let at = index.index(bytes.len() + 1);
                let replacement = insertion.as_bytes();
                bytes.splice(at..at, replacement.iter().copied());
                bytes
            })
    }

    proptest! {
        #[test]
        fn arbitrary_bytes_either_fail_or_hold_hex_digests(content in prop::collection::vec(any::<u8>(), 0..128)) {
            if let Ok(map) = parse_checksums(&content) {
                for digest in map.values() {
                    let text = digest.as_str().unwrap();
                    prop_assert_eq!(text.len(), 64);
                    prop_assert!(text.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
                }
            }
        }

        #[test]
        fn mutated_manifests_either_fail_or_hold_hex_digests(content in mutated_manifest()) {
            if let Ok(map) = parse_checksums(&content) {
                for digest in map.values() {
                    let text = digest.as_str().unwrap();
                    prop_assert_eq!(text.len(), 64);
                    prop_assert!(text.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
                }
            }
        }

        #[test]
        fn generated_checksum_manifests_round_trip((text, entries) in valid_manifest()) {
            let map = parse_checksums(text.as_bytes()).unwrap();
            prop_assert_eq!(map.len(), entries.len());
            for (name, digest) in &entries {
                prop_assert_eq!(map.get(name).and_then(Value::as_str), Some(digest.as_str()));
            }
        }

        #[test]
        fn duplicate_checksum_names_are_refused(first in hex_digest(), second in hex_digest()) {
            let text = format!("{first}  same.tar.gz\n{second}  same.tar.gz\n");
            prop_assert!(parse_checksums(text.as_bytes()).is_err());
        }
    }
}
