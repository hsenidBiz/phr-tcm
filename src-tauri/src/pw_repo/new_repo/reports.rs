//! The new repo's reports, kept by TCM: the repo keeps only the last one.
//!
//! In the app's own data folder, one folder per clone:
//! `<run id>/index.html`, `<run id>.json`, `<run id>.meta.json` (the
//! environment) and `<run id>.list` (its run list). The newest `KEPT` are kept. **Only names in
//! the run id format are ever removed, and a link is never followed.**

use super::listing::{PROJECT, SPECS};
use super::running::is_run_id;
use super::environments;
use crate::pw_repo::runner::{self, LastResult, PwReport, ReportStats};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How many runs' reports are kept for one clone.
pub const KEPT: usize = 20;

pub const NO_FOLDER: &str = "The app has no folder of its own for the reports, so nothing was run.";
pub const NOT_KEPT: &str = "That report is no longer kept.";
pub const NOT_PREPARED: &str = "The run's report could not be prepared, so nothing was run. Settings → Logs has the details.";

/// The clean-up stage's project, whose failure does not stop a test running.
const CLEANUP_PROJECT: &str = "cleanup";

fn dir_cell() -> std::sync::MutexGuard<'static, Option<PathBuf>> {
    static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
    DIR.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sets the folder the reports are kept in (under the app's local data), from
/// the app's setup.
pub fn set_dir(dir: PathBuf) {
    *dir_cell() = Some(dir);
}

/// The clone's own folder of reports: named by a hash of its path, compared
/// as `runner::chosen_clone` compares paths. Not made here.
pub fn folder(clone: &Path) -> Result<PathBuf, String> {
    let dir = dir_cell().clone().ok_or_else(|| NO_FOLDER.to_string())?;
    let mut path = clone.to_string_lossy().trim().replace('\\', "/").trim_end_matches('/').to_string();
    if cfg!(windows) {
        path = path.to_lowercase();
    }
    Ok(dir.join(&runner::fingerprint_hash(&path)[..16]))
}

/// Where run `id`'s run list is written: an absolute path beside its report.
pub fn run_list_path(clone: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(list_file(&folder(clone)?, id))
}

fn list_file(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.list"))
}

fn meta_file(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.meta.json"))
}

fn json_file(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.json"))
}

/// Notes which environment run `id` is in, before it starts.
pub(super) fn write_meta(folder: &Path, id: &str, env: &str) -> Result<(), String> {
    let text = serde_json::json!({ "env": env }).to_string();
    runner::write_list_file(&meta_file(folder, id), &text).map_err(|e| {
        crate::applog::warn(format!("pw-repo: a run's note could not be written: {e}"));
        NOT_PREPARED.to_string()
    })
}

/// Removes the note and the run list of a run that did not start.
pub(super) fn forget_run(folder: &Path, id: &str) {
    remove(&meta_file(folder, id));
    remove(&list_file(folder, id));
}

/// The environment run `id`'s note names, when it is an environment's name.
fn env_of(folder: &Path, id: &str) -> Option<String> {
    let text = std::fs::read_to_string(meta_file(folder, id)).ok()?;
    let env = serde_json::from_str::<Value>(&text).ok()?.get("env")?.as_str()?.to_string();
    environments::is_name(&env).then_some(env)
}

/// A folder that is really one, not a link to one.
fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Whether run `id` left a report: a stopped run leaves none.
fn has_report(folder: &Path, id: &str) -> bool {
    real_dir(&folder.join(id)) && folder.join(id).join("index.html").is_file()
}

/// Every run id a file or folder in `folder` is named for, newest first.
fn run_ids(folder: &Path) -> Vec<String> {
    let ids: BTreeSet<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|name| {
            let id = [".meta.json", ".json", ".list"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(&name);
            is_run_id(id).then(|| id.to_string())
        })
        .collect();
    ids.into_iter().rev().collect()
}

/// Removes a file or a folder. Of a link, only the link itself.
fn remove(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    let gone = if meta.is_symlink() {
        // A link to a folder is removed as a folder, one to a file as a file.
        std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path))
    } else if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    if let Err(e) = gone {
        crate::applog::warn(format!("pw-repo: an old report could not be removed: {:?}", e.kind()));
    }
}

/// Keeps run `current` (the one starting) and the newest `KEPT - 1` reports,
/// and removes every other run's files, those of stopped runs included.
pub fn trim(folder: &Path, current: &str) {
    if !real_dir(folder) {
        return;
    }
    let ids = run_ids(folder);
    let kept: BTreeSet<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| *id != current && has_report(folder, id))
        .take(KEPT - 1)
        .chain([current])
        .collect();
    for id in ids.iter().filter(|id| !kept.contains(id.as_str())) {
        remove(&folder.join(id));
        remove(&json_file(folder, id));
        remove(&meta_file(folder, id));
        remove(&list_file(folder, id));
    }
}

/// The clone's kept reports, newest first.
pub fn list(clone: &Path) -> Vec<PwReport> {
    let Ok(folder) = folder(clone) else { return Vec::new() };
    run_ids(&folder)
        .into_iter()
        .filter(|id| has_report(&folder, id))
        .map(|id| PwReport {
            env: env_of(&folder, &id),
            stats: runner::cached_stats(&json_file(&folder, &id), stats_of),
            run_id: id,
        })
        .collect()
}

/// A kept report's `index.html`.
pub fn report_index(clone: &Path, run_id: &str) -> Result<PathBuf, String> {
    let refused = || NOT_KEPT.to_string();
    let folder = folder(clone).map_err(|_| refused())?;
    if !is_run_id(run_id) || !has_report(&folder, run_id) {
        return Err(refused());
    }
    Ok(folder.join(run_id).join("index.html"))
}

/// Environment `env`'s kept runs that left a report, newest first.
fn runs_of<'a>(folder: &'a Path, env: &'a str) -> impl Iterator<Item = String> + 'a {
    run_ids(folder).into_iter().filter(move |id| has_report(folder, id) && env_of(folder, id).as_deref() == Some(env))
}

/// Whether run `id`'s sign-in or another setup step failed.
fn setup_failed(folder: &Path, id: &str) -> bool {
    runner::cached_stats(&json_file(folder, id), stats_of).is_some_and(|s| s.setup_failed)
}

/// Run `id`'s result for each test `chromium` ran, keyed by test id; `None`
/// when its JSON is missing or cut off, which says nothing about any test.
fn results_in(folder: &Path, id: &str) -> Option<HashMap<String, LastResult>> {
    let text = std::fs::read_to_string(json_file(folder, id)).ok()?;
    let json = serde_json::from_str::<Value>(&text).ok()?;
    json.get("suites")?.as_array()?;
    Some(
        runner::specs_of(&json)
            .into_iter()
            .filter(|s| s.file.starts_with(SPECS))
            .filter_map(|s| {
                let status = s.tests.iter().find(|(p, _)| p == PROJECT).map(|(_, s)| s.as_str())?;
                Some((runner::test_id(&s.file, &s.title_path), runner::result_of(status)?))
            })
            .collect(),
    )
}

/// The newest report of environment `env` that reads and in which tests ran
/// (a failed sign-in's says nothing about them): its run id and results.
pub(super) fn last_results(clone: &Path, env: &str) -> (Option<String>, HashMap<String, LastResult>) {
    let none = (None, HashMap::new());
    let Ok(folder) = folder(clone) else { return none };
    let found = runs_of(&folder, env)
        .filter(|id| !setup_failed(&folder, id))
        .find_map(|id| results_in(&folder, &id).map(|results| (id, results)));
    match found {
        Some((id, results)) => (Some(id), results),
        None => none,
    }
}

/// What failed in environment `env`'s newest report.
pub(super) struct Failures {
    pub(super) setup_failed: bool,
    /// Test ids; a flaky test passed and is not one. `None` when the report
    /// cannot be read.
    pub(super) tests: Option<HashSet<String>>,
}

/// `None` when the environment has no kept report.
pub(super) fn last_failures(clone: &Path, env: &str) -> Option<Failures> {
    let folder = folder(clone).ok()?;
    let id = runs_of(&folder, env).next()?;
    let tests = results_in(&folder, &id)
        .map(|results| results.into_iter().filter(|(_, r)| *r == LastResult::Failed).map(|(t, _)| t).collect());
    Some(Failures { setup_failed: setup_failed(&folder, &id), tests })
}

// ---- A report's numbers ---------------------------------------------------------

#[derive(Deserialize)]
struct Report {
    #[serde(default)]
    suites: Vec<Suite>,
    #[serde(default)]
    stats: Duration,
}

#[derive(Deserialize, Default)]
struct Duration {
    #[serde(default, deserialize_with = "runner::count")]
    duration: u32,
}

#[derive(Deserialize)]
struct Suite {
    #[serde(default)]
    suites: Vec<Suite>,
    #[serde(default)]
    specs: Vec<SpecRead>,
}

#[derive(Deserialize)]
struct SpecRead {
    #[serde(default)]
    file: String,
    #[serde(default)]
    tests: Vec<TestRead>,
}

#[derive(Deserialize)]
struct TestRead {
    #[serde(default, rename = "projectName")]
    project: String,
    #[serde(default)]
    status: String,
}

/// The numbers of the tests under `specs/`: the stages are not counted.
/// Playwright's own totals count a failed sign-in as one failure and the
/// picks as skipped, so `setup_failed` says when that is what happened.
fn stats_of(text: &str) -> Option<ReportStats> {
    fn walk(suite: &Suite, out: &mut ReportStats, setup: &mut bool) {
        for spec in &suite.specs {
            for test in &spec.tests {
                if !spec.file.starts_with(SPECS) {
                    *setup |= test.status == "unexpected" && test.project != CLEANUP_PROJECT;
                    continue;
                }
                match test.status.as_str() {
                    "expected" => out.passed += 1,
                    "unexpected" => out.failed += 1,
                    "flaky" => out.flaky += 1,
                    "skipped" => out.skipped += 1,
                    _ => {}
                }
            }
        }
        for child in &suite.suites {
            walk(child, out, setup);
        }
    }
    let report = serde_json::from_str::<Report>(text).ok()?;
    let mut out = ReportStats { passed: 0, failed: 0, flaky: 0, skipped: 0, duration_ms: report.stats.duration, setup_failed: false };
    let mut setup = false;
    for suite in &report.suites {
        walk(suite, &mut out, &mut setup);
    }
    out.setup_failed = setup && out.passed + out.failed + out.flaky == 0;
    Some(out)
}
