//! Verification of one signed native release asset before any installation mutation.

use openai_responses_proxy_rust_runtime::errors;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use serde_json::{Map, Value, json};

use openai_responses_proxy_rust_runtime::identity;
use openai_responses_proxy_rust_serving::serving::{digest, inventory};

use super::{encoded, system_tools};

mod archive;
use self::archive::{parse_archive_name, parse_checksums, parse_tar};

/// The release asset receipt schema version.
pub const RECEIPT_SCHEMA: i64 = 1;
const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;
const SIGNATURE_TIMEOUT: Duration = Duration::from_secs(30);
const MANIFEST_FIELDS: [&str; 7] = [
    "schema_version",
    "product",
    "version",
    "platform",
    "archive",
    "archive_sha256",
    "files",
];

/// One archived file admitted from a verified release asset.
#[derive(Clone, Debug)]
pub struct ArtifactFile {
    /// Relative path inside the archive.
    pub path: String,
    /// Archive member mode and type bits as octal text (for example `100644` or `100755`).
    pub mode: String,
    /// SHA-256 digest of the file bytes.
    pub sha256: String,
    /// The file bytes.
    pub content: Vec<u8>,
}

/// A verified release asset ready for installation.
#[derive(Clone, Debug)]
pub struct AdmittedArtifact {
    /// The release version.
    pub version: String,
    /// The release platform id.
    pub platform: String,
    /// The archive file name.
    pub archive: String,
    /// SHA-256 digest of the archive bytes.
    pub archive_sha256: String,
    /// SHA-256 digest of the checksum manifest.
    pub checksum_manifest_sha256: String,
    /// SHA-256 digest of the trust anchor.
    pub trust_anchor_sha256: String,
    /// The serving file paths listed in the manifest.
    pub serving_files: Vec<String>,
    /// Aggregate digest of the serving payload.
    pub serving_payload_sha256: String,
    /// The admitted files with their bytes.
    pub files: Vec<ArtifactFile>,
    /// The release asset receipt value.
    pub receipt: Value,
    /// SHA-256 digest of the canonical receipt bytes.
    pub receipt_sha256: String,
}

fn is_archive_metadata(path: &str) -> bool {
    path == "LICENSE" || path == "THIRD_PARTY_NOTICES"
}

fn sha256_bytes(content: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content);
    format!("{:x}", hasher.finalize())
}

fn install_error(message: impl Into<String>) -> errors::ProductError {
    errors::plain(message)
}

/// The released host platform this process can install on.
pub fn host_platform() -> errors::Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("macos-arm64"),
        ("linux", "x86_64") => Ok("linux-x86_64"),
        _ => Err(errors::plain(
            "native installation is supported only on macos-arm64 and linux-x86_64",
        )),
    }
}

fn verify_signature(checksums: &[u8], signature: &Path, anchor: &[u8]) -> errors::Result<()> {
    let ssh_keygen = system_tools::posix_tool("ssh-keygen")
        .ok_or_else(|| install_error("release signature tool is unavailable"))?;
    let directory = std::env::temp_dir().join(format!(
        "{}-admit-{}-{}",
        identity::PRODUCT_SLUG,
        std::process::id(),
        encoded::uuid_hex32()
    ));
    std::fs::create_dir(&directory)
        .map_err(|_| install_error("release trust anchor is unavailable"))?;
    let materialised = directory.join("allowed-signers");
    let result = (|| -> errors::Result<()> {
        std::fs::write(&materialised, anchor)
            .map_err(|_| install_error("release trust anchor is unavailable"))?;
        std::fs::set_permissions(&materialised, std::fs::Permissions::from_mode(0o600))
            .map_err(|_| install_error("release trust anchor is unavailable"))?;
        let signature_text = signature.to_string_lossy().into_owned();
        let anchor_text = materialised.to_string_lossy().into_owned();
        let found = system_tools::run_bounded(
            &ssh_keygen,
            &[
                "-Y",
                "find-principals",
                "-s",
                &signature_text,
                "-f",
                &anchor_text,
            ],
            Some(checksums),
            SIGNATURE_TIMEOUT,
            "release signature principal lookup",
        )?;
        let principals: Vec<String> = found
            .stdout_text()
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        if found.code != 0 || principals.len() != 1 {
            return Err(install_error(
                "release signature has no unique authorized principal",
            ));
        }
        let verified = system_tools::run_bounded(
            &ssh_keygen,
            &[
                "-Y",
                "verify",
                "-f",
                &anchor_text,
                "-I",
                &principals[0],
                "-n",
                identity::RELEASE_NAMESPACE,
                "-s",
                &signature_text,
            ],
            Some(checksums),
            SIGNATURE_TIMEOUT,
            "release signature verification",
        )?;
        if verified.code != 0 {
            return Err(install_error("release signature verification failed"));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

fn manifest_document(
    manifest: &[u8],
    archive: &str,
    archive_bytes: &[u8],
    version: &str,
    platform: &str,
) -> errors::Result<Map<String, Value>> {
    let value: Value = serde_json::from_slice(manifest)
        .map_err(|_| install_error("release platform manifest is malformed"))?;
    let Value::Object(document) = value else {
        return Err(install_error("release platform manifest is malformed"));
    };
    let fields_ok = document.len() == MANIFEST_FIELDS.len()
        && MANIFEST_FIELDS
            .iter()
            .all(|field| document.contains_key(*field));
    let archive_name = format!("{}-{version}-{platform}.tar.gz", identity::PRODUCT_SLUG);
    let consistent = fields_ok
        && encoded::value_eq(
            document.get("schema_version").unwrap_or(&Value::Null),
            &json!(1),
        )
        && document.get("product").and_then(Value::as_str) == Some(identity::PRODUCT_SLUG)
        && document.get("version").and_then(Value::as_str) == Some(version)
        && document.get("platform").and_then(Value::as_str) == Some(platform)
        && document.get("archive").and_then(Value::as_str) == Some(&archive_name)
        && document.get("archive_sha256").and_then(Value::as_str)
            == Some(sha256_bytes(archive_bytes).as_str())
        && document.get("files").is_some_and(Value::is_object)
        && archive == archive_name;
    if !consistent {
        return Err(install_error("release platform manifest is inconsistent"));
    }
    Ok(document)
}

fn canonical_member(relative: &str) -> errors::Result<()> {
    let relative = relative.strip_suffix('/').unwrap_or(relative);
    if relative.is_empty()
        || relative.starts_with('/')
        || relative.contains('\\')
        || relative
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(install_error("release archive contains an invalid member"));
    }
    Ok(())
}

fn archive_files(
    archive: &[u8],
    document: &Map<String, Value>,
    version: &str,
    platform: &str,
) -> errors::Result<Vec<ArtifactFile>> {
    let Some(Value::Object(files)) = document.get("files") else {
        return Err(install_error("release archive inventory is invalid"));
    };
    let mut expected: Vec<String> = files.keys().cloned().collect();
    expected.sort();
    let required = inventory::executable();
    let has_required = expected.contains(&required);
    let only_runtime = expected
        .iter()
        .all(|path| is_archive_metadata(path) || inventory::is_runtime_file(path));
    if expected.is_empty() || !has_required || !only_runtime {
        return Err(install_error("release archive inventory is invalid"));
    }
    let gzip = system_tools::posix_tool("gzip")
        .ok_or_else(|| install_error("release decompression tool is unavailable"))?;
    let decompressed = system_tools::run_bounded(
        &gzip,
        &["-dc"],
        Some(archive),
        Duration::from_secs(120),
        "release archive decompression",
    )?;
    if decompressed.code != 0 {
        return Err(install_error("release archive is malformed"));
    }
    let members = parse_tar(&decompressed.stdout)?;
    let prefix = format!("{}-{version}-{platform}/", identity::PRODUCT_SLUG);
    let mut seen = std::collections::BTreeSet::new();
    let mut blobs = Vec::new();
    for member in members {
        let Some(relative) = member.name.strip_prefix(&prefix) else {
            return Err(install_error("release archive contains an invalid member"));
        };
        if member.directory {
            if relative.is_empty() {
                continue;
            }
            let trimmed = relative.strip_suffix('/').unwrap_or(relative);
            canonical_member(trimmed)?;
            continue;
        }
        canonical_member(relative)?;
        if !seen.insert(relative.to_string()) || !files.contains_key(relative) {
            return Err(install_error("release archive contains an invalid member"));
        }
        let expected_digest = files
            .get(relative)
            .and_then(Value::as_str)
            .ok_or_else(|| install_error("release archive inventory is invalid"))?;
        let observed = sha256_bytes(&member.content);
        if observed != expected_digest {
            return Err(install_error("release archive member digest mismatch"));
        }
        if is_archive_metadata(relative) {
            if member.mode != 0o644 {
                return Err(install_error("release archive member mode is invalid"));
            }
            continue;
        }
        let executable = relative == required;
        let expected_mode = if executable { 0o755 } else { 0o644 };
        if member.mode != expected_mode {
            return Err(install_error("release archive member mode is invalid"));
        }
        blobs.push(ArtifactFile {
            path: relative.to_string(),
            mode: if executable { "100755" } else { "100644" }.to_string(),
            sha256: observed,
            content: member.content,
        });
    }
    let expected_files: std::collections::BTreeSet<String> = expected.iter().cloned().collect();
    if seen != expected_files {
        return Err(install_error("release archive inventory is invalid"));
    }
    let present: std::collections::BTreeSet<String> =
        blobs.iter().map(|blob| blob.path.clone()).collect();
    let mut expected_blobs: Vec<String> = expected
        .into_iter()
        .filter(|path| !is_archive_metadata(path))
        .collect();
    expected_blobs.sort();
    if present.iter().cloned().collect::<Vec<String>>() != expected_blobs {
        return Err(install_error("release archive inventory is invalid"));
    }
    blobs.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(blobs)
}

fn receipt(
    version: &str,
    platform: &str,
    archive: &str,
    archive_sha256: &str,
    checksums: &[u8],
    anchor: &[u8],
    blobs: &[ArtifactFile],
) -> errors::Result<(Value, String)> {
    let serving_files: Vec<String> = blobs.iter().map(|blob| blob.path.clone()).collect();
    let mut digests = Map::new();
    for blob in blobs {
        digests.insert(blob.path.clone(), Value::String(blob.sha256.clone()));
    }
    let serving_payload_sha256 =
        inventory::validated_serving_payload_sha256(Value::Object(digests))?;
    let payload: Vec<Value> = blobs
        .iter()
        .map(|blob| {
            json!({
                "path": blob.path,
                "mode": blob.mode,
                "blob_oid": blob.sha256,
                "sha256": blob.sha256,
            })
        })
        .collect();
    let value = json!({
        "schema_version": RECEIPT_SCHEMA,
        "verification_scope": "signed-native-release-asset",
        "version": version,
        "platform": platform,
        "archive": archive,
        "archive_sha256": archive_sha256,
        "checksum_manifest_sha256": sha256_bytes(checksums),
        "trust_anchor_sha256": sha256_bytes(anchor),
        "serving_files": serving_files,
        "serving_payload_sha256": serving_payload_sha256,
        "payload": payload,
    });
    let receipt_sha256 = sha256_bytes(&digest::canonical_json(value.clone())?);
    Ok((value, receipt_sha256))
}

/// Admit one archive whose checksum manifest has an authorized SSH signature.
pub fn admit(asset: &Path, trust_anchor: &Path) -> errors::Result<AdmittedArtifact> {
    if !asset.is_file() {
        return Err(install_error("native release archive is unavailable"));
    }
    let archive = asset
        .canonicalize()
        .map_err(|_| install_error("native release archive is unavailable"))?;
    let metadata = std::fs::metadata(&archive)
        .map_err(|_| install_error("native release archive is unavailable"))?;
    if !metadata.is_file() || metadata.len() > MAX_ASSET_BYTES {
        return Err(install_error(
            "native release archive is unavailable or too large",
        ));
    }
    let archive_name = archive
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| install_error("native release archive name is invalid"))?;
    let (version, platform) = parse_archive_name(archive_name)
        .ok_or_else(|| install_error("native release archive name is invalid"))?;
    if platform != host_platform()? {
        return Err(install_error("release platform does not match this host"));
    }
    let manifest_path = archive.with_file_name(format!(
        "{}-{platform}.manifest.json",
        identity::PRODUCT_SLUG
    ));
    let checksums_path = archive.with_file_name("SHA256SUMS");
    let signature_path = archive.with_file_name("SHA256SUMS.sig");
    if !trust_anchor.is_file() {
        return Err(install_error("release trust anchor is unavailable"));
    }
    let anchor = trust_anchor
        .canonicalize()
        .map_err(|_| install_error("release trust anchor is unavailable"))?;
    for (path, label) in [
        (&manifest_path, "platform manifest"),
        (&checksums_path, "checksum manifest"),
        (&signature_path, "checksum signature"),
        (&anchor, "trust anchor"),
    ] {
        if !path.is_file() {
            return Err(install_error(format!("release {label} is unavailable")));
        }
    }
    let checksums = std::fs::read(&checksums_path)
        .map_err(|_| install_error("release assets could not be read"))?;
    let anchor_bytes =
        std::fs::read(&anchor).map_err(|_| install_error("release assets could not be read"))?;
    verify_signature(&checksums, &signature_path, &anchor_bytes)?;
    let archive_bytes =
        std::fs::read(&archive).map_err(|_| install_error("release assets could not be read"))?;
    let manifest_bytes = std::fs::read(&manifest_path)
        .map_err(|_| install_error("release assets could not be read"))?;
    let checksum_map = parse_checksums(&checksums)?;
    let archive_sha256 = sha256_bytes(&archive_bytes);
    let manifest_sha256 = sha256_bytes(&manifest_bytes);
    let digests_match = checksum_map.get(archive_name).and_then(Value::as_str)
        == Some(archive_sha256.as_str())
        && checksum_map
            .get(
                manifest_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(""),
            )
            .and_then(Value::as_str)
            == Some(manifest_sha256.as_str());
    if !digests_match {
        return Err(install_error(
            "release assets do not match signed SHA256SUMS",
        ));
    }
    let document = manifest_document(
        &manifest_bytes,
        archive_name,
        &archive_bytes,
        &version,
        &platform,
    )?;
    let files = archive_files(&archive_bytes, &document, &version, &platform)?;
    let (receipt, receipt_sha256) = receipt(
        &version,
        &platform,
        archive_name,
        &archive_sha256,
        &checksums,
        &anchor_bytes,
        &files,
    )?;
    let serving_files = files.iter().map(|blob| blob.path.clone()).collect();
    let serving_payload_sha256 = receipt
        .get("serving_payload_sha256")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(AdmittedArtifact {
        version,
        platform,
        archive: archive_name.to_string(),
        archive_sha256,
        checksum_manifest_sha256: sha256_bytes(&checksums),
        trust_anchor_sha256: sha256_bytes(&anchor_bytes),
        serving_files,
        serving_payload_sha256,
        files,
        receipt,
        receipt_sha256,
    })
}

#[cfg(test)]
mod tests;
