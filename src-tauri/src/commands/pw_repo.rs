//! The Playwright tab: the team's Playwright repo, read from its clone
//! folder. Offered while the Playwright module is on (`modules::on`), and
//! refused while it is off. The clone folder itself is the app setting
//! Export to Playwright uses (`set_playwright_clone`).
//!
//! The commands here are the current repo's (PHR-PLAYWRIGHT-AUTOMATION):
//! each takes its folder through `chosen_current`, which refuses the new
//! repo's. Listing, running and the reports take either (`chosen`), and hand
//! the new repo's to `pw_new_repo`.

use super::pw_new_repo;
use crate::pw_repo::kind::{self, RepoKind};
use crate::pw_repo::new_repo::reports;
use crate::pw_repo::ask::Ask;
use crate::pw_repo::process::{self, Launch, RepoRun, RunEvent};
use crate::pw_repo::runner::{self, BrowserMode, PwReport, RunAction, RunPreview, RunStart, TestTree};
use crate::pw_export::export::{self, ExportResult};
use crate::pw_repo::handoff;
use crate::pw_repo::specs_status::{self, SpecsStatus};
use crate::pw_repo::structure::{self, RepoStructure};
use crate::pw_repo::sync::{self, SyncRow};
use crate::pw_repo::users::{self, AccountChange, AccountRefs, ChangeOutcome, RepoAccount};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri_specta::Event;

/// A sink that emits a run's events to the webview as `PwOutput` / `PwDone`.
pub(super) fn emitter(app: tauri::AppHandle) -> process::Sink {
    emitter_for(app, None, None)
}

/// `emitter`, naming on each line the ask and environment of the new repo's
/// command it is from.
pub(super) fn emitter_for(app: tauri::AppHandle, ask: Option<String>, env: Option<String>) -> process::Sink {
    Arc::new(move |event| match event {
        RunEvent::Output { run, line } => {
            let _ = crate::events::PwOutput { run, line, ask: ask.clone(), env: env.clone() }.emit(&app);
        }
        RunEvent::Done { run, code } => {
            let _ = crate::events::PwDone { run, code }.emit(&app);
        }
    })
}

/// Refused where the tab is not offered; else the saved folder `clone` is,
/// with which repo it is for: the webview's path is never trusted on its own.
pub(crate) fn chosen(clone: &str) -> Result<(PathBuf, RepoKind), String> {
    crate::pw_repo::ensure_offered(crate::modules::on(crate::modules::Module::Playwright))?;
    let s = crate::app_settings::current();
    kind::which(clone, &s.playwright_clone, &s.playwright_new_clone)
}

/// `chosen`, for what only the current repo has.
fn chosen_current(clone: &str) -> Result<PathBuf, String> {
    match chosen(clone)? {
        (path, RepoKind::Current) => Ok(path),
        _ => Err(runner::NOT_THE_CHOSEN_CLONE.to_string()),
    }
}

/// Runs `body` off the async workers with the clone's path and a starter
/// for `npx playwright …` there: it waits on repo commands. With `wait`,
/// each start waits for a short command (another listing, an accounts
/// command) to free the slot instead of being refused at once.
async fn blocking<T: Send + 'static>(
    clone: String,
    wait: bool,
    body: impl FnOnce(&std::path::Path, runner::Starter) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let clone = chosen_current(&clone)?;
    tauri::async_runtime::spawn_blocking(move || {
        let wait = if wait { process::SLOT_WAIT } else { std::time::Duration::ZERO };
        let start = |args: &[String]| Launch::repo(&clone, "npx", args, process::resolve_here).map(|l| l.waiting(wait));
        body(&clone, &start)
    })
    .await
    .map_err(|_| process::COULD_NOT_START.to_string())?
}

/// What the clone at `clone` holds, and the health line. Read only.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_repo_structure(clone: String) -> Result<RepoStructure, String> {
    let _t = crate::pw_repo::timed("pw_repo_structure");
    let clone = chosen_current(&clone)?;
    structure::structure_for(true, &clone.to_string_lossy(), structure::node_found())
}

/// How many spec files the clone holds and a fingerprint of them. A walk of
/// file metadata only: it opens no file and starts no process, so the header
/// can ask it every minute.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_repo_specs_status(clone: String) -> Result<SpecsStatus, String> {
    let _t = crate::pw_repo::timed("pw_repo_specs_status");
    match chosen(&clone)? {
        (clone, RepoKind::Current) => specs_status::read(&clone),
        (clone, RepoKind::New) => specs_status::read_new(&clone),
    }
}

/// Makes the feature folder `path` (under `suites/`) in the clone, with
/// `test-cases/` and `specs/` kept in git by a `.gitkeep` each. Writes
/// nothing when it refuses (`new_folder::create_feature`).
#[tauri::command(async)]
#[specta::specta]
pub fn pw_repo_create_folder(clone: String, path: String) -> Result<crate::pw_repo::new_folder::NewFolder, String> {
    let _t = crate::pw_repo::timed("pw_repo_create_folder");
    let clone = chosen_current(&clone)?;
    crate::pw_export::clone::open(&clone)?;
    crate::pw_repo::new_folder::create_feature(&clone, &path)
}

/// What renaming the folder `from` to `to` (both under `suites/`) would break
/// in the clone, and which of the app's own export settings move with it.
/// Read only (`rename_folder::check`).
#[tauri::command(async)]
#[specta::specta]
pub fn pw_repo_rename_folder_check(
    app: tauri::AppHandle,
    clone: String,
    from: String,
    to: String,
) -> Result<crate::pw_repo::rename_folder::RenameCheck, String> {
    let _t = crate::pw_repo::timed("pw_repo_rename_folder_check");
    let clone = chosen_current(&clone)?;
    crate::pw_export::clone::open(&clone)?;
    let maps = super::pw_export::export_env_root(&app);
    let sync = super::pw_export::sync_dir(&app).ok();
    crate::pw_repo::rename_folder::check(&clone, maps.as_deref(), sync.as_deref(), &from, &to)
}

/// Renames the folder `from` to `to` (both under `suites/`) on disk. With
/// anything the check lists and `confirmed` false it refuses with the list
/// and moves nothing. The app's own export placements move with the folder;
/// the repo's files are never rewritten and nothing is deleted. Refused while
/// a repo command is running, which may be reading the folder.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_repo_rename_folder(
    app: tauri::AppHandle,
    clone: String,
    from: String,
    to: String,
    confirmed: bool,
) -> Result<crate::pw_repo::rename_folder::RenameDone, String> {
    let _t = crate::pw_repo::timed("pw_repo_rename_folder");
    let clone = chosen_current(&clone)?;
    crate::pw_export::clone::open(&clone)?;
    // The repo command slot is held while the folder is read and moved, so a
    // run cannot start in the middle of it; it is freed on every path out.
    let _slot = process::hold("Renaming a folder")
        .map_err(|_| "A Playwright command is running. Wait for it to finish, then rename the folder.".to_string())?;
    // The placements to move are the export environment's, whichever
    // environment is active: its folder is let through the write guard for
    // as long as the rename runs.
    // No export-environment change or Save map interleaves with the rename.
    let _records = crate::pw_export::mapping::records_lock().lock().unwrap_or_else(|e| e.into_inner());
    let maps = super::pw_export::export_env_root(&app);
    let _allowed = maps.as_deref().map(crate::autorun::roots::allow_writes_to);
    let sync = super::pw_export::sync_dir(&app).ok();
    let done = crate::pw_repo::rename_folder::rename(&clone, maps.as_deref(), sync.as_deref(), &from, &to, confirmed)?;
    // Folder names only: the clone's own path stays out of the log.
    let last = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    crate::applog::info(format!(
        "pw-repo: renamed folder {} to {} ({} export placements moved)",
        last(&done.from),
        last(&done.to),
        done.placements_updated
    ));
    Ok(done)
}

/// The repo command going now: its run id, how it is named, and whether it
/// is a short command (a listing, a dry count, an accounts command) rather
/// than a test run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PwRunning {
    pub run: u32,
    pub label: String,
    pub brief: bool,
    /// Which repo started it.
    pub kind: RepoKind,
    /// The environment of any new-repo command (a listing, a dry count, a
    /// run); `None` for the current repo's.
    pub env: Option<String>,
    /// The new repo's run this is, for a window that opens while it goes.
    pub repo_run: Option<RepoRun>,
    /// The id the webview gave the press or query this is for; `None` for the
    /// current repo's.
    pub ask: Option<String>,
}

/// End run `run` and every process it started. A run already over is fine.
#[tauri::command]
#[specta::specta]
pub fn pw_repo_stop(run: u32) -> Result<(), String> {
    let _t = crate::pw_repo::timed("pw_repo_stop");
    crate::pw_repo::ensure_offered(crate::modules::on(crate::modules::Module::Playwright))?;
    process::stop(run)
}

/// Stops the ask `ask` of the new repo wherever it is, and nothing else; a
/// stopped ask starts nothing afterwards, one whose command has not arrived
/// yet included (`ask`). `false` when no such ask is going.
#[tauri::command]
#[specta::specta]
pub fn pw_stop_ask(ask: String) -> Result<bool, String> {
    let _t = crate::pw_repo::timed("pw_stop_ask");
    crate::pw_repo::ensure_offered(crate::modules::on(crate::modules::Module::Playwright))?;
    Ok(crate::pw_repo::ask::stop(&ask))
}

/// The repo command going now, if any.
#[tauri::command]
#[specta::specta]
pub fn pw_repo_running() -> Result<Option<PwRunning>, String> {
    let _t = crate::pw_repo::timed("pw_repo_running");
    crate::pw_repo::ensure_offered(crate::modules::on(crate::modules::Module::Playwright))?;
    Ok(process::running_details().map(|r| PwRunning { run: r.run, label: r.label, brief: r.brief, kind: r.kind, env: r.env, repo_run: r.repo_run, ask: r.ask }))
}

/// The clone's tests as a tree, from `npx playwright test --list`. The
/// session's listing is reused unless `refresh`; ADO ids and last results
/// are read again either way. `env` is the new repo's environment, and `None`
/// for the current repo (so too in `pw_run` and `pw_preview`).
#[tauri::command]
#[specta::specta]
pub async fn pw_list(
    app: tauri::AppHandle,
    clone: String,
    env: Option<String>,
    refresh: bool,
    ask: Option<String>,
) -> Result<TestTree, String> {
    let _t = crate::pw_repo::timed("pw_list");
    match chosen(&clone)? {
        (_, RepoKind::Current) => {
            let show = emitter(app);
            blocking(clone, true, move |clone, start| runner::list(clone, refresh, &show, start)).await
        }
        (path, RepoKind::New) => {
            let show = emitter_for(app, ask.clone(), env.clone());
            pw_new_repo::list(path, env, refresh, ask.map(|id| Ask::begin(&id)), show).await
        }
    }
}

/// Runs the picked tests, every test, or last time's failures, the way
/// `npm run qa` does: the run list, the dry count, then the run. A count that
/// disagrees refuses with both numbers. A debug run of more than one test
/// answers `ConfirmDebug` until `confirm` is true. The new repo answers
/// `ConfirmRun` instead (`new_repo::running::run`).
#[tauri::command]
#[specta::specta]
pub async fn pw_run(
    app: tauri::AppHandle,
    clone: String,
    env: Option<String>,
    picked: Vec<String>,
    action: RunAction,
    mode: BrowserMode,
    confirm: bool,
    ask: Option<String>,
) -> Result<RunStart, String> {
    let _t = crate::pw_repo::timed("pw_run");
    match chosen(&clone)? {
        (_, RepoKind::Current) => {
            let show = emitter(app);
            blocking(clone, false, move |clone, start| runner::run(clone, &picked, action, mode, confirm, &show, start)).await
        }
        (path, RepoKind::New) => {
            let show = emitter_for(app, ask.clone(), env.clone());
            pw_new_repo::run(path, env, picked, action, mode, confirm, ask.map(|id| Ask::begin(&id)), show).await
        }
    }
}

/// The run list and the command a run would use, without running it.
#[tauri::command]
#[specta::specta]
pub async fn pw_preview(
    app: tauri::AppHandle,
    clone: String,
    env: Option<String>,
    picked: Vec<String>,
    action: RunAction,
    mode: BrowserMode,
    ask: Option<String>,
) -> Result<RunPreview, String> {
    let _t = crate::pw_repo::timed("pw_preview");
    match chosen(&clone)? {
        (_, RepoKind::Current) => {
            let show = emitter(app);
            blocking(clone, false, move |clone, start| runner::preview(clone, &picked, action, mode, &show, start)).await
        }
        (path, RepoKind::New) => {
            let show = emitter_for(app, ask.clone(), env.clone());
            pw_new_repo::preview(path, env, picked, action, mode, ask.map(|id| Ask::begin(&id)), show).await
        }
    }
}

/// The clone's archived reports, newest first: the clone's own for the
/// current repo, the ones the app keeps for the new one.
#[tauri::command]
#[specta::specta]
pub async fn pw_reports(clone: String) -> Result<Vec<PwReport>, String> {
    let _t = crate::pw_repo::timed("pw_reports");
    let (clone, kind) = chosen(&clone)?;
    // The first read parses every report: on a blocking thread.
    tauri::async_runtime::spawn_blocking(move || match kind {
        RepoKind::Current => runner::reports(&clone),
        RepoKind::New => reports::list(&clone),
    })
    .await
    .map_err(|e| {
        crate::applog::warn(format!("pw-repo: the reports could not be read: {e}"));
        runner::REPORTS_NOT_READ.to_string()
    })
}

/// Opens one archived report's `index.html` in the default browser.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_open_report(clone: String, run_id: String) -> Result<(), String> {
    let _t = crate::pw_repo::timed("pw_open_report");
    let (clone, kind) = chosen(&clone)?;
    let index = match kind {
        RepoKind::Current => runner::report_index(&clone, &run_id)?,
        RepoKind::New => reports::report_index(&clone, &run_id)?,
    };
    tauri_plugin_opener::open_path(&index, None::<&str>).map_err(|e| {
        crate::applog::warn(format!("pw-repo: a report could not be opened: {e}"));
        runner::REPORT_NOT_OPENED.to_string()
    })
}

/// Runs `body` off the async workers with the clone's path and a starter
/// for `npm run users …` there, which waits for a short command (a
/// listing, another accounts command) to free the slot.
async fn blocking_users<T: Send + 'static>(
    clone: String,
    body: impl FnOnce(&std::path::Path, users::Starter) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let clone = chosen_current(&clone)?;
    tauri::async_runtime::spawn_blocking(move || {
        let start = |args: &[String]| Launch::repo(&clone, "npm", args, process::resolve_here).map(|l| l.waiting(process::SLOT_WAIT));
        body(&clone, &start)
    })
    .await
    .map_err(|_| process::COULD_NOT_START.to_string())?
}

/// The clone's test accounts, read from its `src/users/users.json`: no
/// repo command, no wait for the run slot. No password: Show asks for one
/// with `pw_users_password`.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_users_list(clone: String) -> Result<Vec<RepoAccount>, String> {
    let _t = crate::pw_repo::timed("pw_users_list");
    users::accounts(&chosen_current(&clone)?)
}

/// What uses each account, from `npm run users -- list --json`: asked for
/// after the list, as a short repo command. Only the command's end reaches
/// the webview (`PwDone`), never a line of its output.
#[tauri::command]
#[specta::specta]
pub async fn pw_users_refs(app: tauri::AppHandle, clone: String) -> Result<Vec<AccountRefs>, String> {
    let _t = crate::pw_repo::timed("pw_users_refs");
    let show = emitter(app);
    blocking_users(clone, move |clone, start| users::refs(clone, &show, start)).await
}

/// Account `key`'s password, for Show and nothing else. Read from the
/// clone's `src/users/users.json`, never logged.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_users_password(clone: String, key: String) -> Result<String, String> {
    let _t = crate::pw_repo::timed("pw_users_password");
    users::password(&chosen_current(&clone)?, &key)
}

/// A change to the accounts through `npm run users`. Without `apply` it
/// returns the command's preview and writes nothing; with `apply` it writes
/// and lists the accounts again. A refusal is the command's own words,
/// passwords hidden.
#[tauri::command]
#[specta::specta]
pub async fn pw_users_change(app: tauri::AppHandle, clone: String, change: AccountChange, apply: bool) -> Result<ChangeOutcome, String> {
    let _t = crate::pw_repo::timed("pw_users_change");
    let show = emitter(app);
    blocking_users(clone, move |clone, start| users::change(clone, &change, apply, &show, start)).await
}

/// Every case exported to this clone for this project, and every script of
/// the project never exported, each with its state (`pw_repo::sync`).
/// Read only.
#[tauri::command]
#[specta::specta]
pub async fn pw_sync_states(app: tauri::AppHandle, clone: String, org: String, project: String) -> Result<Vec<SyncRow>, String> {
    let _t = crate::pw_repo::timed("pw_sync_states");
    let root = super::pw_export::export_root(&app)?;
    let dir = super::pw_export::sync_dir(&app)?;
    let configured = crate::app_settings::current().playwright_clone;
    blocking(clone, false, move |_, _| sync::states(&dir, &root, &configured, &org, &project)).await
}

/// Finish in the repo: for `cases` (what an export just wrote), one prompt
/// per test-case file that runs `/gen-test` steps 4, 5, 6 and 7 on them in
/// the clone (`pw_repo::handoff`), into the spec of the same stem. Each case
/// must be one this app exported, with
/// its raw spec and section in the clone. Only text: nothing is started.
#[tauri::command]
#[specta::specta]
pub async fn pw_handoff(
    app: tauri::AppHandle,
    clone: String,
    org: String,
    project: String,
    cases: Vec<i32>,
) -> Result<Vec<handoff::HandoffCard>, String> {
    let _t = crate::pw_repo::timed("pw_handoff");
    let dir = super::pw_export::sync_dir(&app)?;
    let autorun = super::pw_export::export_root(&app)?;
    let configured = crate::app_settings::current().playwright_clone;
    let written = super::pw_export::written(&configured);
    blocking(clone, false, move |root, _| {
        let record = sync::load(&sync::record_path(&dir, &configured, &org, &project))?;
        let runs = crate::autorun::store::list_runs(&autorun);
        let mapped: BTreeMap<i32, String> = cases
            .iter()
            .filter_map(|&id| export::mapped_user_key(&autorun, &org, &project, id, &runs).map(|k| (id, k)))
            .collect();
        handoff::cards_at(root, &record, &written, &mapped, &cases)
    })
    .await
}

/// Exports `cases` again through Export to Playwright's own all-or-nothing
/// write, and records them: each one's section rewritten from Azure DevOps
/// (the repo's Added by engineer, Also and Assertion floor blocks kept),
/// its raw spec replaced, its `index.json` entry kept or added. Every other
/// section and file stays as it is. A refusal writes nothing
/// and leaves the record as it was. Each case is placed by its Module as
/// Azure DevOps has it now, else as it was at its last export.
///
/// A case the repo no longer has anywhere refuses the whole Update before
/// anything is read or written (`sync::refuse_gone`).
///
/// A case this app exported may be replaced; one the repo has that this
/// app did not export (InRepoNotFromApp) only when it is in `replace`, the
/// cases the person ticked. Update out of date sends none.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn pw_sync_update(
    app: tauri::AppHandle,
    clone: String,
    org: String,
    project: String,
    cases: Vec<i32>,
    replace: Vec<i32>,
    module_ref: Option<String>,
    preconditions_ref: Option<String>,
) -> Result<ExportResult, String> {
    let _t = crate::pw_repo::timed("pw_sync_update");
    update(app, clone, org, project, cases, replace, module_ref, preconditions_ref).await
}

/// Add new: exports every case with a script that the repo has in none of
/// its places (`sync::add_new`), through the same write as Update, and
/// nothing else. Which cases is worked out here, not taken from the
/// webview, and the write refuses any case the repo has. A new case that
/// cannot be exported on its own is left out and listed with why
/// (`export::add_new_with`); the rest go as one all-or-nothing write.
#[tauri::command]
#[specta::specta]
pub async fn pw_sync_add_new(
    app: tauri::AppHandle,
    clone: String,
    org: String,
    project: String,
    module_ref: Option<String>,
    preconditions_ref: Option<String>,
) -> Result<ExportResult, String> {
    let _t = crate::pw_repo::timed("pw_sync_add_new");
    let root = super::pw_export::export_root(&app)?;
    let dir = super::pw_export::sync_dir(&app)?;
    let configured = crate::app_settings::current().playwright_clone;
    let (o, p) = (org.clone(), project.clone());
    let (d, r, c) = (dir.clone(), root.clone(), configured.clone());
    let rows = blocking(clone.clone(), false, move |_, _| sync::states(&d, &r, &c, &o, &p)).await?;
    let cases = sync::add_new(&rows);
    if cases.is_empty() {
        return Ok(super::pw_export::nothing_written());
    }
    let record = sync::load(&sync::record_path(&dir, &configured, &org, &project))?;
    // Only the cases that could go are read; a read that fails for one is
    // that case left out, not Add new refused.
    let to_read = export::worth_reading(&root, &cases);
    let (docs, unread) = read_docs_each(&app, &org, &project, &to_read, module_ref.as_deref(), preconditions_ref.as_deref()).await;
    let modules = modules_for(&cases, &docs, &record);
    let result = blocking(clone, false, move |_, _| {
        export::add_new_with(&root, &dir, &org, &project, &cases, &configured, &modules, &docs, &unread)
    })
    .await?;
    super::pw_export::remember_written(&crate::app_settings::current().playwright_clone, &result);
    Ok(result)
}

/// `read_docs` for `cases` together, and when that fails, for each case on
/// its own: the docs read, and the cases that could not be. Each failure is
/// logged.
async fn read_docs_each(
    app: &tauri::AppHandle,
    org: &str,
    project: &str,
    cases: &[i32],
    module_ref: Option<&str>,
    preconditions_ref: Option<&str>,
) -> (BTreeMap<i32, crate::pw_export::test_case::CaseDoc>, Vec<i32>) {
    if cases.is_empty() {
        return (BTreeMap::new(), vec![]);
    }
    match super::pw_export::read_docs(app, org, project, cases, module_ref, preconditions_ref).await {
        Ok(docs) => return (docs, vec![]),
        Err(e) => crate::applog::warn(format!("pw-sync: Add new could not read its cases together ({e}), so each is read on its own")),
    }
    let (mut docs, mut unread) = (BTreeMap::new(), Vec::new());
    for &id in cases {
        match super::pw_export::read_docs(app, org, project, &[id], module_ref, preconditions_ref).await {
            Ok(one) => docs.extend(one),
            Err(e) => {
                crate::applog::warn(format!("pw-sync: Add new could not read case {id}: {e}"));
                unread.push(id);
            }
        }
    }
    (docs, unread)
}

/// Each case's Module as Azure DevOps has it now, else as it was at its
/// last export.
fn modules_for(
    cases: &[i32],
    docs: &BTreeMap<i32, crate::pw_export::test_case::CaseDoc>,
    record: &sync::ExportRecord,
) -> BTreeMap<i32, String> {
    cases
        .iter()
        .map(|id| {
            let now = docs.get(id).map(|d| d.module.trim().to_string()).filter(|m| !m.is_empty());
            let then = record.cases.get(id).map(|e| e.module.clone()).unwrap_or_default();
            (*id, now.unwrap_or(then))
        })
        .collect()
}

/// The body of Update and Add new.
#[allow(clippy::too_many_arguments)]
async fn update(
    app: tauri::AppHandle,
    clone: String,
    org: String,
    project: String,
    cases: Vec<i32>,
    replace: Vec<i32>,
    module_ref: Option<String>,
    preconditions_ref: Option<String>,
) -> Result<ExportResult, String> {
    chosen_current(&clone)?;
    let root = super::pw_export::export_root(&app)?;
    if cases.is_empty() {
        return Ok(super::pw_export::nothing_written());
    }
    let dir = super::pw_export::sync_dir(&app)?;
    let configured = crate::app_settings::current().playwright_clone;
    let record = sync::load(&sync::record_path(&dir, &configured, &org, &project))?;
    let replace = sync::update_replace(&record, &cases, &replace);
    // Refuse an unexportable selection before any request is made, as
    // Export does, placing each case by the Module it was exported by. A
    // case never exported has no Module yet: the write itself checks it,
    // once Azure DevOps has given its Module. A case the repo has that may
    // not be replaced is refused here for all of them.
    let recorded: BTreeMap<i32, String> =
        cases.iter().filter_map(|id| record.cases.get(id).map(|e| (*id, e.module.clone()))).collect();
    {
        let known: Vec<i32> = recorded.keys().copied().collect();
        let (root, org, project, configured) = (root.clone(), org.clone(), project.clone(), configured.clone());
        let (all, replace) = (cases.clone(), replace.clone());
        blocking(clone.clone(), false, move |c, _| {
            let found = crate::pw_repo::presence::scan(c)?;
            sync::refuse_gone(&found, &all)?;
            export::refuse_present(&found, &all, &replace)?;
            export::ensure_exportable(&root, &org, &project, &known, &configured, &recorded, &replace)
        })
        .await?;
    }
    let docs = super::pw_export::read_docs(&app, &org, &project, &cases, module_ref.as_deref(), preconditions_ref.as_deref()).await?;
    let modules = modules_for(&cases, &docs, &record);
    let written_to = configured.clone();
    let result = blocking(clone, false, move |_, _| {
        export::write_recorded(&root, &dir, &org, &project, &cases, &configured, &modules, &docs, &replace, None)
    })
    .await?;
    super::pw_export::remember_written(&written_to, &result);
    Ok(result)
}
