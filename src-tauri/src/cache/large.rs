//! The large-value tier of the cache: a value of `keys::LARGE_VALUE_MIN`
//! bytes or more under a key that opts in (`keys::LARGE_VALUE_PREFIXES`)
//! lives in a file of its own in the `cache/` folder beside `cache.json`,
//! which keeps only a marker (`Entry::file`). Everything here is called from
//! `Store`; nothing is public.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::{keys, Entry, Shared};

/// The file a key's large value lives in: the SHA-256 of the key, hex, so
/// no key (a path, a URL) ever has to be a valid file name.
pub(super) fn large_file_name(key: &str) -> String {
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.json")
}

/// The large-value files the entries point at.
pub(super) fn referenced(entries: &HashMap<String, Entry>) -> HashSet<String> {
    entries.values().filter_map(|e| e.file.clone()).collect()
}

/// Where a read finds a value, decided under the lock; the file is read
/// after it is released, so a big parse never stalls other readers.
pub(super) enum Source {
    Memory(serde_json::Value),
    File(PathBuf),
}

/// Names the temp files a large value is staged in, so two puts of one key
/// never write the same temp file.
static STAGED: AtomicU64 = AtomicU64::new(0);

/// How often a rename is tried (a scanner may hold a fresh file for a
/// moment), and how long between tries.
const PLACE_TRIES: u32 = 5;
const PLACE_WAIT: Duration = Duration::from_millis(50);

/// A value being put, as far as its file goes.
pub(super) enum Staged {
    /// Small, or a key that does not opt in, or the store is memory-only:
    /// the value goes in the entry.
    Inline,
    /// Written to `tmp`; renamed to `name` in the large-value folder once
    /// the entry is inserted.
    File { tmp: PathBuf, name: String },
    /// The file could not be written.
    Failed,
}

impl Shared {
    /// Write a large value to a temp file in the large-value folder, ahead
    /// of the data lock (a slow disk must not stall reads). Only a key that
    /// opts in is ever measured.
    pub(super) fn stage(&self, key: &str, value: &serde_json::Value) -> Staged {
        let Some(dir) = &self.large else { return Staged::Inline };
        if !keys::LARGE_VALUE_PREFIXES.iter().any(|p| key.starts_with(p)) {
            return Staged::Inline;
        }
        let Ok(text) = serde_json::to_string(value) else { return Staged::Inline };
        if text.len() < keys::LARGE_VALUE_MIN {
            return Staged::Inline;
        }
        let name = large_file_name(key);
        let tmp = dir.join(format!("{name}.{}.tmp", STAGED.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::create_dir_all(dir);
        if std::fs::write(&tmp, text).is_err() {
            let _ = std::fs::remove_file(&tmp);
            crate::applog::warn("cache: a large value could not be written to its file, so it is not kept".to_string());
            return Staged::Failed;
        }
        Staged::File { tmp, name }
    }

    /// Rename a staged file to its final name, a few times if it is held.
    /// Whether it is in place; a failure is logged and the temp file removed.
    pub(super) fn place(&self, tmp: &std::path::Path, name: &str) -> bool {
        let Some(dir) = &self.large else { return false };
        let dest = dir.join(name);
        for attempt in 1..=PLACE_TRIES {
            if std::fs::rename(tmp, &dest).is_ok() {
                return true;
            }
            if attempt < PLACE_TRIES {
                std::thread::sleep(PLACE_WAIT);
            }
        }
        let _ = std::fs::remove_file(tmp);
        crate::applog::warn("cache: a large value's file could not be put in place, so it is not kept".to_string());
        false
    }

    /// Delete the large-value files `had` pointed at that no entry points at
    /// any more. Run under the data lock, after entries were removed or
    /// replaced.
    pub(super) fn drop_gone(&self, had: &HashSet<String>, entries: &HashMap<String, Entry>) {
        let Some(dir) = &self.large else { return };
        if had.is_empty() {
            return;
        }
        let kept = referenced(entries);
        for name in had.difference(&kept) {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }

    /// Delete every file in the large-value folder except those in `keep`.
    pub(super) fn sweep_large(&self, keep: &HashSet<String>) {
        let Some(dir) = &self.large else { return };
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if !keep.contains(e.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// As the cache loads: an entry whose file is gone is dropped (a miss),
    /// and any file no entry points at (a crash left it, or it is a temp
    /// file) is deleted. Whether an entry was dropped.
    pub(super) fn reconcile_large(&self) -> bool {
        let Some(dir) = &self.large else { return false };
        let mut inner = self.lock();
        let before = inner.disk.entries.len();
        inner.disk.entries.retain(|_, e| e.file.as_ref().is_none_or(|n| dir.join(n).is_file()));
        let changed = inner.disk.entries.len() != before;
        let keep = referenced(&inner.disk.entries);
        drop(inner);
        self.sweep_large(&keep);
        changed
    }
}
