//! Putting the hand-over files in the repo: every one, or none. TCM writes
//! nothing else there than `.qa-runs/tcm/<case id>.md`, through no link, and
//! over no file it did not write itself.

use super::{LINE_LABEL, OWN_MARKER};
use crate::ai_tools::{rename_retrying, RENAME_RETRY_WAITS_MS};
use crate::skills::workspace::{is_link, join_no_links};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Where the files go, under the repo's root.
pub const FOLDER: [&str; 2] = [".qa-runs", "tcm"];
/// The most of a hand-over file read back.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

pub const LINKED: &str = "A folder or file on the way to .qa-runs/tcm is a link, which Test Case Manager does not write through.";
pub const NOT_WRITTEN: &str = "The hand-over files could not be written, so none was changed. Close whatever has one open and try again.";

type Rename<'a> = dyn FnMut(&Path, &Path) -> std::io::Result<()> + 'a;

pub(super) fn text_of(path: &Path, limit: u64) -> Option<String> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(limit).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// `.qa-runs/tcm/<id>.md`, when nothing on the way to it is a link.
fn target(clone: &Path, id: i32) -> Result<PathBuf, String> {
    let name = format!("{id}.md");
    join_no_links(clone, &[FOLDER[0], FOLDER[1], &name]).map_err(|_| LINKED.to_string())
}

fn is_own(path: &Path) -> bool {
    text_of(path, 4096).is_some_and(|t| t.trim_start_matches('\u{feff}').starts_with(OWN_MARKER))
}

/// Whether case `id`'s hand-over file is there, written by TCM.
pub fn own_file_there(clone: &Path, id: i32) -> bool {
    target(clone, id).is_ok_and(|p| is_own(&p))
}

/// Whether TCM's file for case `id` gives `line` as its script's.
pub fn file_holds(clone: &Path, id: i32, line: &str) -> bool {
    let wanted = format!("{LINE_LABEL} {line}");
    target(clone, id).is_ok_and(|p| is_own(&p) && text_of(&p, MAX_BYTES).is_some_and(|t| t.contains(&wanted)))
}

/// The path to write case `id`'s file at: nothing there, or a file of ours.
fn writable(clone: &Path, id: i32) -> Result<PathBuf, String> {
    let path = target(clone, id)?;
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Ok(meta) if meta.is_file() && !is_link(&meta) && is_own(&path) => Ok(path),
        Ok(_) => Err(format!(
            "The file .qa-runs/tcm/{id}.md was not written by Test Case Manager, so it is left as it is. Move or rename it, then prepare case {id} again."
        )),
        Err(_) => Err(NOT_WRITTEN.to_string()),
    }
}

/// A rename, tried again while another program holds the file.
fn renamed(rename: &mut Rename, from: &Path, to: &Path) -> bool {
    let mut kind = None;
    let mut noting = |a: &Path, b: &Path| rename(a, b).inspect_err(|e| kind = Some(e.kind()));
    let done = rename_retrying(from, to, &mut noting, &mut std::thread::sleep).is_ok();
    if let Some(kind) = kind.filter(|_| !done) {
        crate::applog::warn(format!("pw-repo: a hand-over file could not be moved: {kind:?}"));
    }
    done
}

/// Removes `path`, tried again while another program holds it.
fn removed(path: &Path) -> bool {
    let mut result = std::fs::remove_file(path);
    for wait in RENAME_RETRY_WAITS_MS {
        match &result {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32)) => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                result = std::fs::remove_file(path);
            }
            _ => break,
        }
    }
    result.map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, |()| true)
}

/// The case and kind of a name this module gives a file on its way in:
/// `<id>.md.tcm-tmp-<n>-<n>` or `<id>.md.tcm-old-<n>-<n>`.
fn leftover(name: &str) -> Option<(i32, bool)> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (id, rest) = name.split_once(".md.tcm-")?;
    let (old, rest) = rest.strip_prefix("old-").map(|r| (true, r)).or_else(|| rest.strip_prefix("tmp-").map(|r| (false, r)))?;
    let (process, n) = rest.split_once('-')?;
    (digits(id) && digits(process) && digits(n)).then(|| id.parse().ok().map(|id| (id, old))).flatten()
}

/// What a Prepare that was stopped left behind: a replaced file whose case
/// has none now is put back, then the rest is removed.
pub fn clear_leftovers(clone: &Path) {
    let Ok(folder) = join_no_links(clone, &FOLDER) else { return };
    let Ok(entries) = std::fs::read_dir(&folder) else { return };
    let mut found = Vec::new();
    // The newest replaced file of each case.
    let mut newest: BTreeMap<i32, (SystemTime, PathBuf)> = BTreeMap::new();
    for entry in entries.flatten() {
        let Some((id, old)) = leftover(&entry.file_name().to_string_lossy()) else { continue };
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if !meta.is_file() || is_link(&meta) {
            continue;
        }
        if old && is_own(&path) {
            let when = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if newest.get(&id).is_none_or(|(at, _)| *at < when) {
                newest.insert(id, (when, path.clone()));
            }
        }
        found.push(path);
    }
    let mut kept = Vec::new();
    for (id, (_, path)) in newest {
        let gone = target(clone, id)
            .is_ok_and(|t| matches!(std::fs::symlink_metadata(t), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
        if gone && !target(clone, id).is_ok_and(|t| renamed(&mut |a, b| std::fs::rename(a, b), &path, &t)) {
            // Not put back: it is all there is of that file.
            kept.push(path);
        }
    }
    let left = found.iter().filter(|p| !kept.contains(p) && p.exists() && !removed(p)).count();
    if left + kept.len() > 0 {
        crate::applog::warn(format!("pw-repo: {} hand-over leftovers could not be cleared", left + kept.len()));
    }
}

/// Makes the missing folders of `.qa-runs/tcm`, answering which it made.
fn make_folder(clone: &Path) -> Result<Vec<PathBuf>, String> {
    let mut made = Vec::new();
    let mut folder = clone.to_path_buf();
    for part in FOLDER {
        folder.push(part);
        match std::fs::create_dir(&folder) {
            Ok(()) => made.push(folder.clone()),
            Err(_) if folder.is_dir() => {}
            Err(e) => {
                crate::applog::warn(format!("pw-repo: the hand-over folder could not be made: {:?}", e.kind()));
                made.iter().rev().for_each(|p| drop(std::fs::remove_dir(p)));
                return Err(NOT_WRITTEN.to_string());
            }
        }
    }
    Ok(made)
}

/// One file on its way in.
struct Staged {
    id: i32,
    target: PathBuf,
    new: PathBuf,
    /// Where the file it replaces waits until all are in.
    old: PathBuf,
    moved_old: bool,
    placed: bool,
}

/// Writes each case's file, or none: all are written beside their places
/// first, then moved in, and what was there is put back when one cannot be.
/// `rename` is the seam a test drives.
pub fn write_files(clone: &Path, files: &[(i32, String)], rename: &mut Rename) -> Result<(), String> {
    for (id, _) in files {
        writable(clone, *id)?;
    }
    let made = make_folder(clone)?;
    let mut staged: Vec<Staged> = Vec::new();
    let result = stage(clone, files, &mut staged).and_then(|()| place(clone, &mut staged, rename));
    let Err(why) = result else {
        for s in staged.iter().filter(|s| s.moved_old) {
            removed(&s.old);
        }
        return Ok(());
    };
    let mut not_back = Vec::new();
    for s in staged.iter().rev() {
        // Over the new one, when it is in: never removed first.
        let back = if s.moved_old {
            renamed(rename, &s.old, &s.target)
        } else {
            !s.placed || removed(&s.target)
        };
        if !back {
            not_back.push(s.id);
        }
        removed(&s.new);
    }
    made.iter().rev().for_each(|p| drop(std::fs::remove_dir(p)));
    not_back.sort_unstable();
    Err(if not_back.is_empty() { why } else { not_put_back(&not_back) })
}

fn not_put_back(ids: &[i32]) -> String {
    crate::applog::warn(format!("pw-repo: {} hand-over files could not be put back", ids.len()));
    let ids: Vec<String> = ids.iter().map(i32::to_string).collect();
    let which = match ids.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("cases {} and {last}", rest.join(", ")),
        _ => format!("case {}", ids.join("")),
    };
    format!("The hand-over files could not be written, and what was there before could not be put back for {which}. Check .qa-runs/tcm, then prepare again.")
}

fn stage(clone: &Path, files: &[(i32, String)], staged: &mut Vec<Staged>) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for (id, text) in files {
        let target = target(clone, *id)?;
        let tail = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let new = target.with_extension(format!("md.tcm-tmp-{tail}"));
        let old = target.with_extension(format!("md.tcm-old-{tail}"));
        // `create_new`: never over, and never through, something already there.
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&new).map_err(failed)?;
        staged.push(Staged { id: *id, target, new, old, moved_old: false, placed: false });
        out.write_all(text.as_bytes()).map_err(failed)?;
    }
    Ok(())
}

fn place(clone: &Path, staged: &mut [Staged], rename: &mut Rename) -> Result<(), String> {
    let held = || NOT_WRITTEN.to_string();
    for s in staged {
        // Looked at again just before it is replaced.
        writable(clone, s.id)?;
        if s.target.exists() {
            if !renamed(rename, &s.target, &s.old) {
                return Err(held());
            }
            s.moved_old = true;
        }
        if !renamed(rename, &s.new, &s.target) {
            return Err(held());
        }
        s.placed = true;
    }
    Ok(())
}

fn failed(e: std::io::Error) -> String {
    crate::applog::warn(format!("pw-repo: a hand-over file could not be written: {:?}", e.kind()));
    NOT_WRITTEN.to_string()
}
