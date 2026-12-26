//! Release archive names, checksums, and ustar members.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;

use serde_json::{Map, Value};

use openai_responses_proxy_rust_runtime::identity;
use openai_responses_proxy_rust_serving::serving::digest;

use super::super::records;
use super::install_error;

pub(super) fn parse_archive_name(name: &str) -> Option<(String, String)> {
    let rest = name
        .strip_prefix(identity::PRODUCT_SLUG)?
        .strip_prefix('-')?;
    let rest = rest.strip_suffix(".tar.gz")?;
    let (version, platform) = rest.split_once('-')?;
    if !records::is_version_text(version) || platform.is_empty() {
        return None;
    }
    let valid = platform.split('-').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    });
    if !valid {
        return None;
    }
    Some((version.to_string(), platform.to_string()))
}

pub(super) fn parse_checksums(content: &[u8]) -> errors::Result<Map<String, Value>> {
    let text = std::str::from_utf8(content)
        .map_err(|_| install_error("release checksum manifest is malformed"))?;
    let mut parsed = Map::new();
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        let (checksum, name) = line
            .split_once("  ")
            .ok_or_else(|| install_error("release checksum manifest is malformed"))?;
        if !digest::is_sha256_text(checksum)
            || name.is_empty()
            || Path::new(name).file_name().and_then(|part| part.to_str()) != Some(name)
            || parsed.contains_key(name)
        {
            return Err(install_error("release checksum manifest is malformed"));
        }
        parsed.insert(name.to_string(), Value::String(checksum.to_string()));
    }
    Ok(parsed)
}

#[derive(Clone, Debug)]
pub(super) struct Member {
    pub(super) name: String,
    pub(super) directory: bool,
    pub(super) mode: u32,
    pub(super) content: Vec<u8>,
}

pub(super) fn field_text(field: &[u8]) -> errors::Result<String> {
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    std::str::from_utf8(&field[..end])
        .map(|text| text.to_string())
        .map_err(|_| install_error("release archive is malformed"))
}

pub(super) fn octal(field: &[u8]) -> errors::Result<u64> {
    let text = String::from_utf8_lossy(field)
        .trim_matches(|character: char| character == '\0' || character == ' ')
        .to_string();
    if text.is_empty() {
        return Ok(0);
    }
    if !text
        .chars()
        .all(|character| ('0'..='7').contains(&character))
    {
        return Err(install_error("release archive is malformed"));
    }
    u64::from_str_radix(&text, 8).map_err(|_| install_error("release archive is malformed"))
}

pub(super) fn parse_tar(bytes: &[u8]) -> errors::Result<Vec<Member>> {
    let mut members = Vec::new();
    let mut offset = 0usize;
    while offset + 512 <= bytes.len() {
        let header = &bytes[offset..offset + 512];
        if header.iter().all(|byte| *byte == 0) {
            return Ok(members);
        }
        let magic = &header[257..262];
        if magic != b"ustar" {
            return Err(install_error("release archive is malformed"));
        }
        let stored = octal(&header[148..156])?;
        let mut sum: u64 = 0;
        for (index, byte) in header.iter().enumerate() {
            sum += if (148..156).contains(&index) {
                32
            } else {
                u64::from(*byte)
            };
        }
        if sum != stored {
            return Err(install_error("release archive is malformed"));
        }
        let name = field_text(&header[0..100])?;
        let prefix = field_text(&header[345..500])?;
        let full_name = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let mode = octal(&header[100..108])?;
        let size = octal(&header[124..136])? as usize;
        let typeflag = header[156];
        let directory = typeflag == b'5';
        if !directory && typeflag != b'0' && typeflag != 0 {
            return Err(install_error("release archive contains an invalid member"));
        }
        let start = offset + 512;
        let end = start
            .checked_add(size)
            .ok_or_else(|| install_error("release archive is malformed"))?;
        if end > bytes.len() {
            return Err(install_error("release archive is malformed"));
        }
        members.push(Member {
            name: full_name,
            directory,
            mode: mode as u32,
            content: if directory {
                Vec::new()
            } else {
                bytes[start..end].to_vec()
            },
        });
        let padded = size.div_ceil(512) * 512;
        offset = start
            .checked_add(padded)
            .ok_or_else(|| install_error("release archive is malformed"))?;
    }
    Err(install_error("release archive is malformed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_header(name: &str, size: usize, mode: u32, typeflag: u8) -> Vec<u8> {
        let mut header = vec![0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        let mode = format!("{mode:07o}\0");
        header[100..108].copy_from_slice(mode.as_bytes());
        let size = format!("{size:011o}\0");
        header[124..136].copy_from_slice(size.as_bytes());
        header[156] = typeflag;
        header[257..262].copy_from_slice(b"ustar");
        header[262] = 0;
        header[263..265].copy_from_slice(b"00");
        for byte in &mut header[148..156] {
            *byte = b' ';
        }
        let sum: u64 = header.iter().map(|byte| u64::from(*byte)).sum();
        let checksum = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(checksum.as_bytes());
        header
    }

    fn tar_entry(name: &str, content: &[u8], mode: u32, typeflag: u8) -> Vec<u8> {
        let mut out = tar_header(name, content.len(), mode, typeflag);
        out.extend_from_slice(content);
        let pad = (512 - content.len() % 512) % 512;
        out.extend(std::iter::repeat_n(0u8, pad));
        out
    }

    #[test]
    fn tar_parser_accepts_directories_and_regular_files_only() {
        let mut archive = Vec::new();
        archive.extend(tar_entry("pkg/", b"", 0o755, b'5'));
        archive.extend(tar_entry("pkg/a", b"hello", 0o644, b'0'));
        archive.extend(vec![0u8; 1024]);
        let members = parse_tar(&archive).unwrap();
        assert_eq!(members.len(), 2);
        assert!(members[0].directory);
        assert_eq!(members[1].content, b"hello");
        let mut linked = Vec::new();
        linked.extend(tar_entry("pkg/a", b"", 0o777, b'2'));
        linked.extend(vec![0u8; 1024]);
        assert_eq!(
            parse_tar(&linked).unwrap_err(),
            "release archive contains an invalid member"
        );
    }
}
