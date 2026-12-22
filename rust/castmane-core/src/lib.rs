//! Crash-safe recording core: the Rust port of the `.part` helpers in
//! `src/castmane/recorder.py`.
//!
//! Invariants carried over verbatim from Python (see
//! `docs/RUST_MIGRATION_ROADMAP.md`):
//! - an empty/zero-byte `.part` file is never promoted to its final name;
//! - crash leftovers are never auto-deleted;
//! - promotion is an atomic rename (`os.replace` / `fs::rename`).

pub mod audio;
pub mod camera;
pub mod config;
pub mod i18n;
pub mod i18n_data;
pub mod icons;
pub mod portal;
pub mod proc;
pub mod replay;
pub mod theme;
pub mod theme_data;
pub mod x11;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Atomically rename `tmp` to `final_path` if `tmp` exists and is non-empty.
///
/// Returns `Ok(Some(final_path))` when promoted, `Ok(None)` when the staging
/// file is missing or empty (the crash-safe no-op case). A failed rename
/// (e.g. cross-device) is an `Err`, matching Python's `OSError`.
pub fn finalize_part(tmp: &Path, final_path: &Path) -> io::Result<Option<PathBuf>> {
    match fs::metadata(tmp) {
        Ok(meta) if meta.len() > 0 => {
            fs::rename(tmp, final_path)?;
            Ok(Some(final_path.to_path_buf()))
        }
        _ => Ok(None),
    }
}

/// Strip the trailing `.part` suffix: `take.mp4.part` -> `take.mp4`.
/// Without `.part`, the last extension is dropped (`take.mp4` -> `take`),
/// matching Python's `Path.with_suffix("")`.
pub fn final_name_for_part(tmp: &Path) -> PathBuf {
    let Some(name) = tmp.file_name().and_then(|n| n.to_str()) else {
        return tmp.to_path_buf();
    };
    if let Some(stem) = name.strip_suffix(".part") {
        let mut out = tmp.to_path_buf();
        out.set_file_name(stem);
        out
    } else {
        tmp.with_extension("")
    }
}

/// List leftover `.part` files, sorted. Never fails: an unreadable or
/// missing output dir means "nothing to recover".
pub fn find_stale_parts(output_dir: &Path) -> Vec<PathBuf> {
    let read = match fs::read_dir(output_dir) {
        Ok(read) => read,
        Err(_) => return Vec::new(),
    };
    let mut found = Vec::new();
    for entry in read {
        let Ok(entry) = entry else {
            return Vec::new();
        };
        let path = entry.path();
        let is_part = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".part"));
        if is_part && path.is_file() {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Promote one leftover `.part` via the crash-safe atomic rename.
/// Empty files are not promoted (same rule as [`finalize_part`]).
pub fn recover_part(tmp: &Path) -> io::Result<Option<PathBuf>> {
    finalize_part(tmp, &final_name_for_part(tmp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "castmane-core-test-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finalize_promotes_nonempty_part() {
        let dir = temp_dir("promote");
        let tmp = dir.join("take.mp4.part");
        fs::write(&tmp, b"data").unwrap();
        let final_path = dir.join("take.mp4");
        let done = finalize_part(&tmp, &final_path).unwrap();
        assert_eq!(done, Some(final_path.clone()));
        assert!(final_path.exists() && !tmp.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finalize_never_promotes_empty_part() {
        let dir = temp_dir("empty");
        let tmp = dir.join("take.mp4.part");
        fs::write(&tmp, b"").unwrap();
        let final_path = dir.join("take.mp4");
        assert_eq!(finalize_part(&tmp, &final_path).unwrap(), None);
        assert!(tmp.exists() && !final_path.exists()); // residue kept
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finalize_missing_part_is_none() {
        let dir = temp_dir("missing");
        let tmp = dir.join("nope.mp4.part");
        assert_eq!(finalize_part(&tmp, &dir.join("nope.mp4")).unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn final_name_strips_part_suffix() {
        assert_eq!(
            final_name_for_part(Path::new("a.mp4.part")),
            PathBuf::from("a.mp4")
        );
        assert_eq!(
            final_name_for_part(Path::new("b.mkv.part")),
            PathBuf::from("b.mkv")
        );
        // No `.part`: Python's with_suffix("") drops the last extension.
        assert_eq!(
            final_name_for_part(Path::new("take.mp4")),
            PathBuf::from("take")
        );
    }

    #[test]
    fn find_stale_parts_lists_only_part_files_sorted() {
        let dir = temp_dir("stale");
        assert!(find_stale_parts(&dir.join("missing-dir")).is_empty());
        fs::write(dir.join("take.mp4"), b"x").unwrap();
        let good = dir.join("take_2026-01-01_00-00-00.mp4.part");
        fs::write(&good, b"data").unwrap();
        let empty = dir.join("empty.mkv.part");
        fs::write(&empty, b"").unwrap();
        let found = find_stale_parts(&dir);
        assert_eq!(found, vec![empty, good]); // sorted, take.mp4 excluded
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recover_part_promotes_and_keeps_empty() {
        let dir = temp_dir("recover");
        let tmp = dir.join("take.mp4.part");
        fs::write(&tmp, b"data").unwrap();
        let done = recover_part(&tmp).unwrap();
        assert_eq!(done, Some(dir.join("take.mp4")));
        assert!(!tmp.exists());

        let empty = dir.join("empty.mp4.part");
        fs::write(&empty, b"").unwrap();
        assert_eq!(recover_part(&empty).unwrap(), None);
        assert!(empty.exists()); // crash residue is never auto-deleted
        let _ = fs::remove_dir_all(&dir);
    }
}
