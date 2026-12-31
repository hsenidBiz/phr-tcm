//! Prepare: what stops it, what each file is made from, and the record of
//! what was handed over. The files are put in the repo by `write`: every
//! ticked case's, or none.

use super::record::{self, HandedOver, Record};
use super::states::{self, BAD_COMPONENT};
use super::write::{self, text_of};
use super::{facts, file, fingerprint::short, found, prompts};
use crate::autorun::case_change::CaseChanges;
use crate::autorun::store;
use crate::db::credentials::DbDatabase;
use crate::pw_export::test_case::CaseDoc;
use crate::pw_repo::kind::{self, RepoKind};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

const COMMAND: [&str; 3] = [".claude", "commands", "qa-test-gen.md"];

pub const NOT_READY: &str = "That folder is not ready for a hand-over. Switch the new Playwright repo to the framework/restructure branch and pull, then try again.";
pub const NOT_NOTED: &str = "The files are written, but Test Case Manager could not note that they were handed over, so Sync will not show them as handed over.";
pub const UNCHECKED: &str = "It could not be checked whether this case changed since its script was written.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Prepared {
    pub case_id: i32,
    pub title: String,
    /// The repo already has a test of it, so the prompt asks for a change.
    pub update: bool,
    pub prompt: String,
    /// What to know of this case, as its file says it too.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PrepareResult {
    pub cases: Vec<Prepared>,
    pub record_error: Option<String>,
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
    /// Which cases changed since their scripts were written, and of which
    /// that could not be told.
    pub changes: &'a CaseChanges,
    pub databases: &'a [DbDatabase],
    /// Refuses when `clone` is no longer the chosen new repo.
    pub still_chosen: &'a dyn Fn() -> Result<(), String>,
}

/// Held for a whole Prepare, so two cannot interleave.
static PREPARING: Mutex<()> = Mutex::new(());

struct One {
    text: String,
    record: HandedOver,
    notes: Vec<String>,
}

/// The line to remember beside `now` as what a test may still hold: the one
/// last handed over when the repo holds it, else the one remembered before.
fn previous(h: &HandedOver, tests: Option<&found::CaseTests>, now: &str) -> Option<String> {
    let was = h.short();
    let held = tests.is_some_and(|t| t.tagged.iter().any(|(lines, _)| lines.contains(&was)) || t.named.contains(&was));
    let kept = if held { Some(was) } else { h.previous.clone().or(Some(was)) };
    kept.filter(|p| p != now).or_else(|| h.previous.clone().filter(|p| p != now))
}

/// The file's text for case `id`, and what to record of it. `before` is what
/// was recorded so far, `tests` what the repo has.
fn one(
    r: &Request,
    known: &super::fingerprint::Loaded,
    before: &Record,
    tests: &BTreeMap<i32, found::CaseTests>,
    id: i32,
) -> Result<One, String> {
    let no_script = || format!("Case {id} has no script. Record or write one in Auto Test.");
    let script = store::load_script(r.root, id)
        .map_err(|_| format!("The script of case {id} could not be read. Open it in Auto Test."))?
        .filter(|s| states::ours(s, r.org, r.project))
        .ok_or_else(no_script)?;
    let Some(doc) = r.docs.get(&id) else {
        return Err(format!("Case {id} could not be read from Azure DevOps."));
    };
    if r.changes.changes.iter().any(|c| c.case_id == id) {
        return Err(format!(
            "Case {id} changed since its script was written. Bring the script up to date in Auto Test, then prepare it again."
        ));
    }
    let expanded = known.expand(&script);
    if expanded.is_err() {
        return Err(format!("Case {id}: {BAD_COMPONENT}"));
    }
    let fingerprint = known.fingerprint(&script, &expanded);
    let mut facts = facts::gather(r.root, r.org, r.project, doc, r.clone, r.databases).map_err(|_| {
        // The reason can name a file of this computer.
        crate::applog::warn("pw-repo: a hand-over file could not be made from the project's Auto Test files");
        format!("The hand-over for case {id} could not be made. Open its script in Auto Test and check it.")
    })?;
    if r.changes.unread.contains(&id) {
        facts.notes.push(UNCHECKED.to_string());
    }
    let now = short(&fingerprint);
    let previous = before.cases.get(&id).and_then(|h| previous(h, tests.get(&id), &now));
    let record =
        HandedOver { title: facts.title.clone(), fingerprint, prepared_at: crate::applog::iso_stamp(), previous };
    Ok(One { text: file::render(&facts), record, notes: facts.notes })
}

/// Writes the hand-over file of every case asked for, or none, and records
/// them. A record that cannot be saved leaves the files and says so.
pub fn prepare(r: &Request) -> Result<PrepareResult, String> {
    let _held = PREPARING.lock().unwrap_or_else(|e| e.into_inner());
    (r.still_chosen)()?;
    check_repo(r.clone)?;
    write::clear_leftovers(r.clone);
    let mut seen = BTreeSet::new();
    let ids: Vec<i32> = r.case_ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if ids.is_empty() {
        return Ok(PrepareResult { cases: Vec::new(), record_error: None });
    }
    let known = states::load_project(r.root, r.org, r.project)?;
    let path = record::path(r.dir, &r.clone.to_string_lossy(), r.org, r.project);
    // A record that cannot be read costs the old lines only; saving says so.
    let before = record::load(&path).unwrap_or_default();
    let tests = found::tests_of(r.clone);
    let mut files = Vec::with_capacity(ids.len());
    let mut ready = Vec::with_capacity(ids.len());
    for &id in &ids {
        let made = one(r, &known, &before, &tests, id)?;
        files.push((id, made.text));
        ready.push((id, made.record, made.notes));
    }
    write::write_files(r.clone, &files, &mut |from, to| std::fs::rename(from, to))?;
    let mut cases = Vec::with_capacity(ready.len());
    let mut records = Vec::with_capacity(ready.len());
    for (id, record, notes) in ready {
        let update = tests.contains_key(&id);
        let now = record.short();
        let prompt = if update {
            prompts::update_from(id, &now, record.previous.as_deref())
        } else {
            prompts::new_test(id, &now)
        };
        let title = r.docs.get(&id).map(|d| d.title.clone()).unwrap_or_default();
        cases.push(Prepared { case_id: id, title, update, prompt, notes });
        records.push((id, record));
    }
    let record_error = record::add(&path, records).err().map(|_| {
        crate::applog::warn("pw-repo: the hand-over record could not be saved");
        NOT_NOTED.to_string()
    });
    crate::applog::info(format!("pw-repo: {} hand-over files were written", files.len()));
    Ok(PrepareResult { cases, record_error })
}
