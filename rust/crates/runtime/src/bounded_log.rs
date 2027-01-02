//! `bounded_log`: bounded log lines and segment rotation.
//!
//! `redact` matches the two secret patterns with case-folded letters (`(?i)` matches `i`
//! with `I`, `İ` and `ı`, `k` with `K` and `K`, and `s` with `S` and `ſ`), whitespace that
//! also holds U+001C..U+001F, and word characters that are Unicode letters, numbers or `"_"`.
//! `rotate` moves the segment backups beside the given log path.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::errors;

const LINE_MAX_BYTES: i64 = 1024;
const REDACTED: &str = "[redacted]";

/// Redact a message and truncate it to `max_bytes` (`LINE_MAX_BYTES` when `None`); a negative limit trims that many bytes from the end, and truncated text ends with ` [truncated]`.
#[must_use]
pub fn redact(message: &str, max_bytes: Option<i64>) -> String {
    let flattened = message.replace(['\r', '\n'], " ");
    let first: Vec<char> = flattened.chars().collect();
    let after_first = replace_keyword_pattern(&first);
    let second: Vec<char> = after_first.chars().collect();
    let value = replace_google_pattern(&second);
    let encoded = value.as_bytes();
    let limit = max_bytes.unwrap_or(LINE_MAX_BYTES) as i128;
    if (encoded.len() as i128) > limit {
        let len = encoded.len() as i128;
        let end = if limit >= 0 {
            limit as usize
        } else {
            (len + limit).max(0) as usize
        };
        let prefix = match std::str::from_utf8(&encoded[..end]) {
            Ok(text) => text,
            Err(error) => std::str::from_utf8(&encoded[..error.valid_up_to()]).unwrap_or(""),
        };
        return format!("{prefix} [truncated]");
    }
    value
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

fn is_word(c: char) -> bool {
    // Word characters are Unicode categories L* and N*. Rust's `is_alphanumeric()` also holds
    // Other_Alphabetic marks, so a mark adjacent to a keyword counts as a word character here;
    // inputs never contain that shape.
    c.is_alphanumeric() || c == '_'
}

fn ascii_account_alnum(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// `(?i)` equality of one character against a lowercase ASCII pattern letter.
fn case_insensitive(c: char, lower: char) -> bool {
    if c == lower || c.eq_ignore_ascii_case(&lower) {
        return true;
    }
    matches!((lower, c), ('i', 'İ' | 'ı') | ('k', 'K') | ('s', 'ſ'))
}

fn matches_word(chars: &[char], at: usize, word: &str) -> bool {
    let bytes = word.as_bytes();
    at + bytes.len() <= chars.len()
        && bytes
            .iter()
            .enumerate()
            .all(|(offset, &letter)| case_insensitive(chars[at + offset], letter as char))
}

fn keyword_end(chars: &[char], at: usize) -> Option<usize> {
    if matches_word(chars, at, "authorization") {
        return Some(at + "authorization".len());
    }
    if matches_word(chars, at, "api") {
        let after = at + "api".len();
        if let Some(&separator) = chars.get(after)
            && (separator == '_' || separator == '-')
            && matches_word(chars, after + 1, "key")
        {
            return Some(after + 1 + "key".len());
        }
        if matches_word(chars, after, "key") {
            return Some(after + "key".len());
        }
        return None;
    }
    if matches_word(chars, at, "bearer") {
        return Some(at + "bearer".len());
    }
    None
}

fn spaces(chars: &[char], from: usize) -> usize {
    let mut run = 0;
    while from + run < chars.len() && is_space(chars[from + run]) {
        run += 1;
    }
    run
}

/// The last group of the keyword pattern: a double-quoted string, a single-quoted string, or a
/// run of characters outside whitespace, comma, semicolon, quotes and `}`.
fn match_value(chars: &[char], at: usize) -> Option<usize> {
    let &first = chars.get(at)?;
    if first == '"' || first == '\'' {
        for (offset, &c) in chars[at + 1..].iter().enumerate() {
            if c == first {
                return Some(at + 1 + offset + 1);
            }
        }
        return None;
    }
    if first == '}' || first == ',' || first == ';' || is_space(first) {
        return None;
    }
    let mut end = at + 1;
    while end < chars.len() {
        let c = chars[end];
        if c == '"' || c == '\'' || c == '}' || c == ',' || c == ';' || is_space(c) {
            break;
        }
        end += 1;
    }
    Some(end)
}

fn match_scheme(chars: &[char], at: usize) -> Option<usize> {
    for scheme in ["basic", "bearer"] {
        if matches_word(chars, at, scheme) {
            let after = at + scheme.len();
            let run = spaces(chars, after);
            for used in (1..=run).rev() {
                if let Some(end) = match_value(chars, after + used) {
                    return Some(end);
                }
            }
        }
    }
    None
}

/// The pattern after the keyword, tried in backtracking order.
fn match_after_keyword(chars: &[char], at: usize) -> Option<usize> {
    let quotes: [Option<char>; 2] = match chars.get(at) {
        Some(&quote) if quote == '"' || quote == '\'' => [Some(quote), None],
        _ => [None, None],
    };
    for quote in quotes {
        let after_quote = at + usize::from(quote.is_some());
        let before_colon_space = spaces(chars, after_quote);
        for used_space in (0..=before_colon_space).rev() {
            let after_space = after_quote + used_space;
            let colons: [Option<char>; 2] = match chars.get(after_space) {
                Some(&colon) if colon == ':' || colon == '=' => [Some(colon), None],
                _ => [None, None],
            };
            for colon in colons {
                let after_colon = after_space + usize::from(colon.is_some());
                let after_colon_space = spaces(chars, after_colon);
                for trailing_space in (0..=after_colon_space).rev() {
                    let value_at = after_colon + trailing_space;
                    if let Some(end) = match_scheme(chars, value_at) {
                        return Some(end);
                    }
                    if let Some(end) = match_value(chars, value_at) {
                        return Some(end);
                    }
                }
            }
        }
    }
    None
}

fn replace_keyword_pattern(chars: &[char]) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while at < chars.len() {
        let boundary = at == 0 || !is_word(chars[at - 1]);
        if boundary
            && let Some(after_keyword) = keyword_end(chars, at)
            && let Some(end) = match_after_keyword(chars, after_keyword)
        {
            out.extend(&chars[last..at]);
            out.push_str(REDACTED);
            last = end;
            at = end;
            continue;
        }
        at += 1;
    }
    out.extend(&chars[last..]);
    out
}

fn replace_google_pattern(chars: &[char]) -> String {
    const PREFIX: &[char] = &['g', 'A', 'A', 'A', 'A'];
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while at < chars.len() {
        let boundary = at == 0 || !is_word(chars[at - 1]);
        if boundary
            && chars.len() - at > PREFIX.len()
            && chars[at..at + PREFIX.len()] == *PREFIX
            && ascii_account_alnum(chars[at + PREFIX.len()])
        {
            let mut end = at + PREFIX.len() + 1;
            while end < chars.len() && ascii_account_alnum(chars[end]) {
                end += 1;
            }
            out.extend(&chars[last..at]);
            out.push_str(REDACTED);
            last = end;
            at = end;
            continue;
        }
        at += 1;
    }
    out.extend(&chars[last..]);
    out
}

/// Rotate `path` when adding `incoming_bytes` would exceed `max_bytes`, keeping up to `backup_count` numbered backups; returns the bytes removed for exceeding `max_bytes`, counting an oversized current file and oversized backups, but not a current file deleted for `backup_count <= 0`.
pub fn rotate(
    path: &Path,
    incoming_bytes: i64,
    max_bytes: i64,
    backup_count: i64,
) -> errors::Result<i64> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(0),
    };
    if !metadata.file_type().is_file() {
        return Err(errors::labelled(
            errors::IO,
            "log path is not a regular file",
        ));
    }
    let current_size = metadata.len() as i128;
    let limit = max_bytes as i128;
    if current_size + incoming_bytes as i128 <= limit {
        return Ok(0);
    }
    let mut discarded: i128 = 0;
    if current_size > limit {
        unlink_missing_ok(path)?;
        discarded = current_size;
    } else if backup_count <= 0 {
        unlink_missing_ok(path)?;
    } else {
        unlink_missing_ok(&segment(path, backup_count))?;
        let mut index = backup_count - 1;
        while index >= 1 {
            let source = segment(path, index);
            match fs::metadata(&source) {
                Ok(metadata) if metadata.len() as i128 > limit => {
                    discarded += metadata.len() as i128;
                    unlink_missing_ok(&source)?;
                }
                Ok(_) => replace(&source, &segment(path, index + 1))?,
                Err(_) => {}
            }
            index -= 1;
        }
        replace(path, &segment(path, 1))?;
    }
    let mut index: i128 = 1;
    let last = backup_count as i128;
    while index <= last {
        let part = segment(path, index as i64);
        let size = match fs::metadata(&part) {
            Ok(metadata) => metadata.len() as i128,
            Err(_) => {
                index += 1;
                continue;
            }
        };
        if size > limit {
            discarded += size;
            let _ = fs::remove_file(&part);
        }
        index += 1;
    }
    Ok(discarded as i64)
}

fn segment(path: &Path, index: i64) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{name}.{index}"))
}

fn unlink_missing_ok(path: &Path) -> errors::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(errors::labelled(errors::IO, &error.to_string())),
    }
}

fn replace(from: &Path, to: &Path) -> errors::Result<()> {
    fs::rename(from, to).map_err(|error| errors::labelled(errors::IO, &error.to_string()))
}

/// Format one UTC civil timestamp (`YYYY-MM-DDTHH:MM:SSZ`) for Unix seconds.
#[must_use]
pub fn utc_timestamp_for(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    let (hour, minute, second) = (rem / 3_600, (rem % 3_600) / 60, rem % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Current UTC timestamp.
#[must_use]
pub fn utc_timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    utc_timestamp_for(seconds)
}

/// One operational log line with UTC timestamp and level prefix.
#[must_use]
pub fn operational_line(level: &str, message: &str) -> String {
    format!("{} level={level} {message}", utc_timestamp())
}

#[cfg(test)]
mod tests {
    use super::{operational_line, redact, rotate, utc_timestamp_for};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn redacts_each_secret_shape() {
        let cases = [
            ("Authorization: Basic dXNlcjpwYXNz", "[redacted]"),
            ("{\"api_key\": \"secret value\"}", "{\"[redacted]}"),
            ("api_key='quoted-secret'", "[redacted]"),
            ("\"authorization\": \"Bearer abc.def\"", "\"[redacted]"),
            ("bearer opaque-token", "[redacted]"),
            ("api_key='say \"hi\" secret'", "[redacted]"),
            (
                "token gAAAA-secret_tail-9 and gAAAAx",
                "token [redacted] and [redacted]",
            ),
            ("authorization:", "[redacted]"),
            ("authorization: \"", "[redacted] \""),
            ("authorization\"secret\"", "[redacted]\""),
            ("authorization basic ,", "[redacted] ,"),
            ("authorization basic x", "[redacted]"),
            ("authorization'x", "[redacted]"),
            ("authorization=Bearer abc", "[redacted]"),
            (
                "İSTANBUL bearer ſecret BASIC Key",
                "İSTANBUL [redacted] BASIC Key",
            ),
        ];
        for (message, expected) in cases {
            assert_eq!(redact(message, None), expected, "message {message:?}");
        }
    }

    #[test]
    fn flattens_newlines_and_truncates_with_slice_rules() {
        assert_eq!(redact("line1\r\nline2", None), "line1  line2");
        assert_eq!(redact("héllo", Some(3)), "hé [truncated]");
        assert_eq!(redact("héllo", Some(-4)), "h [truncated]");
        assert_eq!(redact("héllo", Some(-100)), " [truncated]");
        assert_eq!(redact("héllo", Some(5)), "héll [truncated]");
        assert_eq!(redact("héllo", Some(6)), "héllo");
        assert_eq!(redact("héllo", Some(i64::MIN)), " [truncated]");
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("runtime-rs-rotate-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn rejects_non_regular_paths_and_missing_paths() {
        let dir = scratch("non-regular");
        assert_eq!(
            rotate(&dir, 1, 4, 1).unwrap_err(),
            "IoError: log path is not a regular file"
        );
        assert_eq!(rotate(&dir.join("missing.log"), 1, 4, 1).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotates_oversized_current_and_backup_segments() {
        let dir = scratch("oversized");
        let path = dir.join("runtime.log");
        fs::write(&path, b"current").unwrap();
        fs::write(dir.join("runtime.log.1"), b"oversized").unwrap();
        assert_eq!(rotate(&path, 1, 4, 1).unwrap(), 16);
        assert!(!path.exists());
        assert!(!dir.join("runtime.log.1").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shifts_small_backups_and_counts_discarded_tail() {
        let dir = scratch("shift");
        let path = dir.join("runtime.log");
        fs::write(&path, b"abc").unwrap();
        fs::write(dir.join("runtime.log.1"), b"def").unwrap();
        assert_eq!(rotate(&path, 1, 3, 2).unwrap(), 0);
        assert_eq!(fs::read(dir.join("runtime.log.1")).unwrap(), b"abc");
        assert_eq!(fs::read(dir.join("runtime.log.2")).unwrap(), b"def");
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn utc_timestamp_formats_known_instants() {
        assert_eq!(utc_timestamp_for(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp_for(1_704_067_199), "2023-12-31T23:59:59Z");
        assert_eq!(utc_timestamp_for(1_798_588_800), "2026-12-30T00:00:00Z");
        assert_eq!(utc_timestamp_for(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn operational_line_prefixes_timestamp_and_level() {
        let line = operational_line("INFO", "event=probe path=/");
        assert!(line.ends_with("Z level=INFO event=probe path=/"), "{line}");
        assert_eq!(line.matches(' ').count(), 3, "{line}");
    }
}
