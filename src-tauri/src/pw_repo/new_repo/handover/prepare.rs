//! Writing the hand-over files: every ticked case's, or none. TCM writes
//! nothing else in the new repo than `.qa-runs/tcm/<case id>.md`, through no
//! link, and over no file it did not write itself.

use super::record::{self, HandedOver};
use super::states::{self, BAD_COMPONENT};
use super::{facts, file, fingerprint, prompts, OWN_MARKER};
use crate::autorun::case_change::{self, CaseNow};
use crate::autorun::store;
use crate::db::credentials::DbDatabase;
use crate::pw_export::export::load_expanded_named;
use crate::pw_export::test_case::CaseDoc;
use crate::pw_repo::kind::{self, RepoKind};
use crate::skills::workspace::{is_link, join_no_links};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Where the files go, under the repo's root.
pub const FOLDER: [&str; 2] = [".qa-runs", "tcm"];
const COMMAND: [&str; 3] = [".claude", "commands", "qa-test-gen.md"];

pub const NOT_READY: &str = "That folder is not ready for a hand-over. Switch the new Playwright repo to the framework/restructure branch and pull, then try again.";
pub const LINKED: &str = "A folder or file on the way to .qa-runs/tcm is a link, which Test Case Manager does not write through.";
pub const NOT_WRITTEN: &str = "The hand-over files could not be written, so none was changed. Close whatever has one open and try again.";
pub const NOT_NOTED: &str = "The files are written, but Test Case Manager could not note that they were handed over, so Sync will not show them as handed over.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Prepared {
    pub case_id: i32,
    pub title: String,
    /// The repo already has a test of it, so the prompt asks for a change.
    pub update: bool,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PrepareResult {
    pub cases: Vec<Prepared>,
    pub record_error: Option<String>,
}

fn text_of(path: &Path, limit: u64) -> Option<String> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(limit).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether git leaves `.qa-runs/` out, as `text` (a `.gitignore`) says it.
fn ignores_qa_runs(text: &str) -> bool {
    let mut ignored = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim_end) {
        let (negated, rule) = line.strip_prefix('!').map_or((false, line), |r| (true, r));
        let rule = rule.strip_prefix("**/").or_else(|| rule.strip_prefix('/')).unwrap_or(rule);
        if matches!(rule, ".qa-runs" | ".qa-runs/") {
            ignored = !negated;
        }
    }
    ignored
}

/// The new repo, with `/qa-test-gen` and `.qa-runs/` ignored by git.
pub fn check_repo(clone: &Path) -> Result<(), String> {
    let command = COMMAND.iter().fold(clone.to_path_buf(), |p, part| p.join(part));
    let ready = kind::detect(clone) == Ok(RepoKind::New)
        && command.is_file()
        && text_of(&clone.join(".gitignore"), 1024 * 1024).is_some_and(|t| ignores_qa_runs(&t));
    ready.then_some(()).ok_or_else(|| NOT_READY.to_string())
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

/// A rename, tried again for a moment while another program holds the file.
fn renamed(rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>, from: &Path, to: &Path) -> std::io::Result<()> {
    let mut result = rename(from, to);
    for wait in [20, 60, 180] {
        match &result {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                result = rename(from, to);
            }
            _ => break,
        }
    }
    result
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
pub fn write_files(
    clone: &Path,
    files: &[(i32, String)],
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    for (id, _) in files {
        writable(clone, *id)?;
    }
    let made = make_folder(clone)?;
    let mut staged: Vec<Staged> = Vec::new();
    let result = stage(clone, files, &mut staged).and_then(|()| place(clone, files, &mut staged, rename));
    if result.is_err() {
        for s in staged.iter().rev() {
            if s.placed {
                let _ = std::fs::remove_file(&s.target);
            }
            if s.moved_old && renamed(rename, &s.old, &s.target).is_err() {
                crate::applog::warn("pw-repo: a hand-over file could not be put back and was left beside its place");
            }
            let _ = std::fs::remove_file(&s.new);
        }
        made.iter().rev().for_each(|p| drop(std::fs::remove_dir(p)));
        return result;
    }
    for s in &staged {
        if s.moved_old {
            let _ = std::fs::remove_file(&s.old);
        }
    }
    Ok(())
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
        staged.push(Staged { target, new, old, moved_old: false, placed: false });
        out.write_all(text.as_bytes()).map_err(failed)?;
    }
    Ok(())
}

fn place(
    clone: &Path,
    files: &[(i32, String)],
    staged: &mut [Staged],
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    for ((id, _), s) in files.iter().zip(staged) {
        // Looked at again just before it is replaced.
        writable(clone, *id)?;
        if s.target.exists() {
            renamed(rename, &s.target, &s.old).map_err(failed)?;
            s.moved_old = true;
        }
        renamed(rename, &s.new, &s.target).map_err(failed)?;
        s.placed = true;
    }
    Ok(())
}

fn failed(e: std::io::Error) -> String {
    crate::applog::warn(format!("pw-repo: a hand-over file could not be written: {:?}", e.kind()));
    NOT_WRITTEN.to_string()
}

/// What Prepare was asked for, with what was read from Azure DevOps.
pub struct Request<'a> {
    /// Auto Test's store.
    pub root: &'a Path,
    /// The records' folder.
    pub dir: &'a Path,
    pub clone: &'a Path,
    pub org: &'a str,
    pub project: &'a str,
    pub case_ids: &'a [i32],
    pub docs: &'a BTreeMap<i32, CaseDoc>,
    pub now: &'a BTreeMap<i32, CaseNow>,
    pub databases: &'a [DbDatabase],
}

/// Held for a whole Prepare, so two cannot interleave.
static PREPARING: Mutex<()> = Mutex::new(());

/// The file's text for case `id`, and what to record of it.
fn one(r: &Request, id: i32) -> Result<(String, HandedOver), String> {
    let no_script = || format!("Case {id} has no script. Record or write one in Auto Test.");
    let unreadable = || format!("The script of case {id} could not be read. Open it in Auto Test.");
    let script = store::load_script(r.root, id)
        .map_err(|_| unreadable())?
        .filter(|s| states::ours(s, r.org, r.project))
        .ok_or_else(no_script)?;
    let (Some(doc), Some(now)) = (r.docs.get(&id), r.now.get(&id)) else {
        return Err(format!("Case {id} could not be read from Azure DevOps."));
    };
    if script.written_for.as_ref().is_some_and(|w| case_change::change(w, now).is_some()) {
        return Err(format!(
            "Case {id} changed since its script was written. Bring the script up to date in Auto Test, then prepare it again."
        ));
    }
    if load_expanded_named(r.root, r.org, r.project, id, &[]).is_err() {
        return Err(format!("Case {id}: {BAD_COMPONENT}"));
    }
    let unmade = || {
        // The reason can name a file of this computer.
        crate::applog::warn("pw-repo: a hand-over file could not be made from the project's Auto Test files");
        format!("The hand-over for case {id} could not be made. Open its script in Auto Test and check it.")
    };
    let fingerprint = fingerprint::of(r.root, r.org, r.project, id).map_err(|_| unmade())?.ok_or_else(no_script)?;
    let facts = facts::gather(r.root, r.org, r.project, doc, r.clone, r.databases).map_err(|_| unmade())?;
    let record = HandedOver { title: facts.title.clone(), fingerprint, prepared_at: crate::applog::iso_stamp() };
    Ok((file::render(&facts), record))
}

/// Writes the hand-over file of every case asked for, or none, and records
/// them. A record that cannot be saved leaves the files and says so.
pub fn prepare(r: &Request) -> Result<PrepareResult, String> {
    let _held = PREPARING.lock().unwrap_or_else(|e| e.into_inner());
    check_repo(r.clone)?;
    let mut seen = BTreeSet::new();
    let ids: Vec<i32> = r.case_ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if ids.is_empty() {
        return Ok(PrepareResult { cases: Vec::new(), record_error: None });
    }
    let mut files = Vec::with_capacity(ids.len());
    let mut records = Vec::with_capacity(ids.len());
    for &id in &ids {
        let (text, record) = one(r, id)?;
        files.push((id, text));
        records.push((id, record));
    }
    let tests = states::tests_of(r.clone);
    write_files(r.clone, &files, &mut |from, to| std::fs::rename(from, to))?;
    let cases = records
        .iter()
        .map(|(id, record)| {
            let update = tests.contains_key(id);
            let short = record.short();
            let prompt = if update { prompts::update(*id, &short) } else { prompts::new_test(*id, &short) };
            let title = r.docs.get(id).map(|d| d.title.clone()).unwrap_or_default();
            Prepared { case_id: *id, title, update, prompt }
        })
        .collect();
    let path = record::path(r.dir, &r.clone.to_string_lossy(), r.org, r.project);
    let record_error = record::add(&path, records).err().map(|_| {
        crate::applog::warn("pw-repo: the hand-over record could not be saved");
        NOT_NOTED.to_string()
    });
    crate::applog::info(format!("pw-repo: {} hand-over files were written", files.len()));
    Ok(PrepareResult { cases, record_error })
}
