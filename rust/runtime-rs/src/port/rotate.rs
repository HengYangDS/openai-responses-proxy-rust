//! `rotate`: the segment rotation of `bounded_log.py`, over the Python `pathlib` path the
//! binding hands over.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn rotate(
    path: &Path,
    incoming_bytes: i64,
    max_bytes: i64,
    backup_count: i64,
) -> Result<i64, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(0),
    };
    if !metadata.file_type().is_file() {
        return Err("OSError: log path is not a regular file".to_string());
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

fn unlink_missing_ok(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("OSError: {error}")),
    }
}

fn replace(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|error| format!("OSError: {error}"))
}

#[cfg(test)]
mod tests {
    use super::rotate;
    use std::fs;
    use std::path::PathBuf;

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
            "OSError: log path is not a regular file"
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
}
