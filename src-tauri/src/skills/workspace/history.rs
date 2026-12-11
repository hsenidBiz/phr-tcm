//! Clearing a workspace into a dated History folder, and listing both. A
//! clear is one folder rename (the workspace moves whole, nothing is copied
//! or deleted) into `history_root/<stamp>/<feature>`, with a `history.json`
//! record beside the registry. One feature per stamp folder.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::view::status_in;
use super::{is_link, open_in, valid_feature};
use crate::skills::local::read_capped;

/// The record's file name, inside the cleared feature folder.
pub const RECORD: &str = "history.json";

pub const ASK_WAITING: &str = "The assistant is waiting for your answer on this feature. Answer or cancel it, then clear.";
pub const IN_USE: &str = "A file of this feature is open in another program. Close it and try again.";
pub const QUEUE_WAITING: &str = "Test cases from this feature are waiting in the queue. Close this and open Clear again to discard them, or upload them first.";
pub const ALREADY_CLEARED: &str = "Another feature was cleared this same second. Try again in a moment.";
pub const NOT_CLEARED: &str = "That cleared copy is not in History.";
const FAILED: &str = "That could not be done. Settings → Logs has the details.";
const MAX_RECORD_BYTES: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct SkillHistoryEntry {
    pub feature: String,
    pub title: String,
    pub feature_path: String,
    pub wiki: String,
    pub local_only: bool,
    pub module: Option<String>,
    pub feature_name: Option<String>,
    pub area: Option<String>,
    pub analysis: String,
    pub design: String,
    pub upload: String,
    pub case_ids: Vec<i32>,
    /// `None` for a live row, the stamp for a cleared copy.
    pub cleared: Option<String>,
}

/// `^\d{8}T\d{6}Z$`, ASCII digits only.
pub fn valid_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[9..15].iter().all(u8::is_ascii_digit)
}

pub fn stamp_of(now: DateTime<Utc>) -> String {
    now.format("%Y%m%dT%H%M%SZ").to_string()
}

/// `Some(ASK_WAITING)` while the pending question is waiting for this feature.
pub fn ask_blocks(feature: &str) -> Option<&'static str> {
    crate::skills::ask::pending().filter(|p| p.feature.as_deref() == Some(feature)).map(|_| ASK_WAITING)
}

/// Where a read looks: the live workspaces for `None`, else the cleared copy's
/// stamp folder (which holds `<feature>/`). The stamp is validated before any
/// join, and a missing folder or a link answers `NOT_CLEARED`.
pub fn read_root(work_root: PathBuf, history_root: &Path, cleared: Option<&str>) -> Result<PathBuf, String> {
    let Some(stamp) = cleared else { return Ok(work_root) };
    if !valid_stamp(stamp) {
        return Err(NOT_CLEARED.to_string());
    }
    let dir = history_root.join(stamp);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() && !is_link(&meta) => Ok(dir),
        _ => Err(NOT_CLEARED.to_string()),
    }
}

fn entry_of(root: &Path, org: &str, feature: &str, cleared: Option<String>) -> Result<SkillHistoryEntry, String> {
    let (_, reg) = open_in(root, feature, Some(org)).map_err(|(_, m)| m)?;
    let view = status_in(root, org, feature)?;
    Ok(SkillHistoryEntry {
        feature: feature.to_string(),
        title: view.title,
        feature_path: view.feature_path,
        wiki: view.wiki,
        local_only: view.local_only,
        module: view.names.module,
        feature_name: view.names.feature,
        area: view.names.area,
        analysis: view.analysis.state,
        design: view.design.state,
        upload: view.upload.state,
        case_ids: reg.stages.upload.cases.values().filter_map(|id| i32::try_from(*id).ok()).collect(),
        cleared,
    })
}

/// What the queue files under the feature's `upload` folder hold that was never
/// uploaded: `cases` entries with no work item id, and whether a file could not
/// be read (counted as 0 for that file).
#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueState {
    pub cases: u32,
    pub unreadable: bool,
}

/// The feature's queue files: the regular `upload/pbi-*.json` files (not links, not folders).
pub fn queue_files(live: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(live.join("upload")) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        if !(name.starts_with("pbi-") && name.ends_with(".json")) {
            continue;
        }
        match std::fs::symlink_metadata(e.path()) {
            Ok(m) if m.is_file() && !is_link(&m) => out.push(e.path()),
            _ => {}
        }
    }
    out
}

/// What the webview must forget when the feature is cleared: the watches that were
/// stopped, plus every queue file's path (the paths the intake handed the webview),
/// whether or not a watch was live. A file already named by another spelling is not repeated.
pub fn paths_to_drop(live: &Path, stopped: Vec<String>) -> Vec<String> {
    let key = |p: &str| p.replace('/', "\\").to_lowercase();
    let mut out = stopped;
    for f in queue_files(live) {
        let path = f.to_string_lossy().to_string();
        if !out.iter().any(|o| key(o) == key(&path)) {
            out.push(path);
        }
    }
    out
}

/// Counts the cases with no work item id across every `pbi-*.json` under the
/// feature's `upload` folder. Reads local files only. An unreadable or oversized
/// file sets `unreadable` (fail closed) and adds nothing.
pub fn queued_not_uploaded(live: &Path) -> QueueState {
    let mut state = QueueState::default();
    for path in queue_files(live) {
        let doc = match read_capped(&path, MAX_RECORD_BYTES * 16) {
            Ok(Some(text)) => serde_json::from_str::<serde_json::Value>(crate::import_parser::strip_bom(&text)),
            Ok(None) => continue,
            Err(_) => {
                state.unreadable = true;
                continue;
            }
        };
        let Ok(doc) = doc else {
            state.unreadable = true;
            continue;
        };
        let waiting = super::upload::entries_of(&doc).into_iter().filter(|c| crate::import_parser::case_id_of(c).is_none()).count();
        state.cases = state.cases.saturating_add(u32::try_from(waiting).unwrap_or(u32::MAX));
    }
    state
}

/// True while a queue file holds a case with no work item id yet, or cannot be read.
pub fn queue_waiting(live: &Path) -> bool {
    let q = queued_not_uploaded(live);
    q.cases > 0 || q.unreadable
}

/// The queue state of a feature's live workspace.
pub fn queue_state(work_root: &Path, org: &str, feature: &str) -> Result<QueueState, String> {
    let (live, _) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    Ok(queued_not_uploaded(&live))
}

/// The sentence refusing a clear while cases wait in the queue, or `None`.
pub fn queue_blocks(work_root: &Path, org: &str, feature: &str) -> Result<Option<&'static str>, String> {
    let (live, _) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    Ok(queue_waiting(&live).then_some(QUEUE_WAITING))
}

/// What a failed rename tells the person: a file in use, or the general sentence.
pub fn rename_error_sentence(e: &std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) {
        IN_USE
    } else {
        FAILED
    }
}

/// A failure before the rename (making the folders, writing the record).
fn prepare_failed(step: &str, e: &std::io::Error) -> String {
    crate::applog::warn(format!("skills: could not prepare a workspace for the history ({step}): {e}"));
    FAILED.to_string()
}

fn move_failed(e: &std::io::Error) -> String {
    crate::applog::warn(format!("skills: could not move a workspace into the history: {e}"));
    rename_error_sentence(e).to_string()
}

/// A just-released directory watch closes its handle on a background thread, so
/// a rename can meet it for a moment: retry briefly (under half a second).
fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < 8 && (e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

/// Move `work_root/feature` into `history_root/<stamp>/feature`. With `discard_queued` the
/// queue refusal is skipped (the files move with the folder). Pure: the
/// caller checks `ask_blocks`, holds the setup lock and fires the event.
pub fn clear_in(
    work_root: &Path,
    history_root: &Path,
    org: &str,
    feature: &str,
    now: DateTime<Utc>,
    discard_queued: bool,
) -> Result<SkillHistoryEntry, String> {
    let (live, _) = open_in(work_root, feature, Some(org)).map_err(|(_, m)| m)?;
    let queue = queued_not_uploaded(&live);
    let waiting = queue.cases > 0 || queue.unreadable;
    if waiting && !discard_queued {
        return Err(QUEUE_WAITING.to_string());
    }
    let stamp = stamp_of(now);
    let entry = entry_of(work_root, org, feature, Some(stamp.clone()))?;
    if let Err(e) = std::fs::create_dir_all(history_root) {
        return Err(prepare_failed("folder", &e));
    }
    let stamp_dir = history_root.join(&stamp);
    if let Err(e) = std::fs::create_dir(&stamp_dir) {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            return Err(ALREADY_CLEARED.to_string());
        }
        return Err(prepare_failed("stamp", &e));
    }
    let record = live.join(RECORD);
    let written = serde_json::to_vec_pretty(&entry).map_err(std::io::Error::other).and_then(|b| std::fs::write(&record, b));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&record);
        let _ = std::fs::remove_dir(&stamp_dir);
        return Err(prepare_failed("record", &e));
    }
    if let Err(e) = rename_retrying(&live, &stamp_dir.join(feature)) {
        let _ = std::fs::remove_file(&record);
        let _ = std::fs::remove_dir(&stamp_dir);
        return Err(move_failed(&e));
    }
    if waiting {
        crate::applog::info(format!("skills: cleared a feature with {} queued test case(s) that were never uploaded", queue.cases));
    }
    Ok(entry)
}

/// The one valid feature folder of a stamp folder, when it holds exactly that.
fn only_feature(stamp_dir: &Path) -> Option<String> {
    let mut names = std::fs::read_dir(stamp_dir).ok()?.flatten();
    let first = names.next()?;
    if names.next().is_some() {
        return None;
    }
    let name = first.file_name().into_string().ok()?;
    let meta = std::fs::symlink_metadata(first.path()).ok()?;
    (valid_feature(&name) && meta.is_dir() && !is_link(&meta)).then_some(name)
}

fn cleared_entry(history_root: &Path, org: &str, stamp: &str) -> Option<SkillHistoryEntry> {
    let stamp_dir = history_root.join(stamp);
    let meta = std::fs::symlink_metadata(&stamp_dir).ok()?;
    if !meta.is_dir() || is_link(&meta) {
        return None;
    }
    let feature = only_feature(&stamp_dir)?;
    let from_registry = entry_of(&stamp_dir, org, &feature, Some(stamp.to_string())).ok()?;
    let mut entry = match read_capped(&stamp_dir.join(&feature).join(RECORD), MAX_RECORD_BYTES) {
        Ok(Some(text)) => serde_json::from_str::<SkillHistoryEntry>(&text).unwrap_or(from_registry),
        _ => from_registry,
    };
    entry.feature = feature;
    entry.cleared = Some(stamp.to_string());
    Some(entry)
}

/// Live workspaces (by title, then folder), then cleared copies, newest first.
pub fn history_in(work_root: &Path, history_root: &Path, org: &str) -> Vec<SkillHistoryEntry> {
    let mut out: Vec<SkillHistoryEntry> = super::view::workspaces_in(work_root, org)
        .into_iter()
        .filter_map(|w| entry_of(work_root, org, &w.feature, None).ok())
        .collect();
    let mut stamps: Vec<String> = std::fs::read_dir(history_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| valid_stamp(n))
        .collect();
    stamps.sort_by(|a, b| b.cmp(a));
    out.extend(stamps.iter().filter_map(|s| cleared_entry(history_root, org, s)));
    out
}
