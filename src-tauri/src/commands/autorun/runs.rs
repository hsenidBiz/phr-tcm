//! Saved runs, their reports and downloads, and clearing scripts and runs.

use crate::autorun::store;
use crate::autorun::{CaseScript, LocalRun};
use crate::commands::run_environment::change_shown;
use super::*;

#[tauri::command]
#[specta::specta]
pub fn auto_run_save_run(app: tauri::AppHandle, run: LocalRun, environment: String) -> Result<(), String> {
    let root = root(&app)?;
    let ids: Vec<i32> = run.cases.iter().map(|c| c.case_id).collect();
    change_shown(&root, &environment, || save_run_at(&root, run))?;
    release_stepped_run(&ids);
    Ok(())
}

/// A watched run's result was saved: the run has ended, and the case it
/// was stepping (one of `case_ids`) may have its script deleted again. A
/// browser busy with something else right now keeps its note until it
/// closes.
pub fn release_stepped_run(case_ids: &[i32]) {
    if let Some(mut slot) = try_lock_briefly(&SESSION) {
        if let Some(s) = slot.as_mut() {
            release_saved(&mut s.stepping, case_ids);
        }
    }
}

/// A step of `guard`'s case runs: the browser keeps the note for that
/// case, and one for another case it held is let go.
pub fn hold_stepped_run(held: &mut Option<store::Replaying>, guard: store::Replaying) {
    if held.as_ref().map(store::Replaying::case_id) != Some(guard.case_id()) {
        *held = Some(guard);
    }
}

/// A run naming `case_ids` was saved: the note is let go when its case is
/// one of them.
pub fn release_saved(held: &mut Option<store::Replaying>, case_ids: &[i32]) {
    if held.as_ref().is_some_and(|g| case_ids.contains(&g.case_id())) {
        *held = None;
    }
}

/// `auto_run_save_run` for a given data root. The first save of a run - a
/// supervised one, which the screen builds - records the active
/// environment's name; a run already on disk keeps whatever it has, so an
/// old run reviewed later is never stamped with today's environment.
pub fn save_run_at(root: &std::path::Path, mut run: LocalRun) -> Result<(), String> {
    if !safe_run_id(&run.id) {
        return Err(format!("run id {:?} is not a safe filename", run.id));
    }
    let first = matches!(store::load_run(root, &run.id), Ok(None));
    if run.environment.is_none() && first {
        run.environment = crate::environments::active(root).ok().map(|e| e.name);
    }
    store::save_run_guarded(root, &run)?;
    // A supervised run's first save comes once, after its pictures are
    // taken: the shots folder is pruned then. A later save (the Review
    // screen's) adds no pictures, so it does not read every run to prune.
    if first {
        for record in &run.cases {
            if let Some(o) = crate::autorun::proven::outcome_of_record(record) {
                crate::autorun::proven::note_outcome(root, record.case_id, o);
            }
        }
        store::prune_old_shots(root);
    }
    Ok(())
}

#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_list_runs(app: tauri::AppHandle) -> Vec<LocalRun> {
    match root(&app) {
        Ok(r) => store::list_runs(&r),
        Err(_) => vec![],
    }
}

/// `Ok(None)` for a run id nobody has saved - the review screen uses this
/// to load a run for the Send-to-Azure-DevOps screen without pulling every
/// run in the list.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_load_run(app: tauri::AppHandle, run_id: String) -> Result<Option<LocalRun>, String> {
    store::load_run(&root(&app)?, &run_id)
}

/// Said when a report is asked for a run this machine no longer has.
pub const REPORT_RUN_GONE: &str = "this run is no longer on this machine";

/// The pure half of [`auto_run_open_report`]: one run as a single HTML page
/// (`autorun::report`), written atomically to `<root>/reports/<run id>.html`
/// - the same file, overwritten, on every open. The reports folder sits
/// beside the shots folder, which is how the page links its pictures
/// (`../shots/<name>`). "Is Auto Test on" is passed in, the way the
/// Test files commands take it, so a locked build's refusal is testable.
/// The run id is checked with `store::safe_run_id` before anything touches
/// the disk, since it becomes a file name. The scripts on this machine
/// supply a failed action's words and a case's area. Returns the file's
/// path, for the opener.
///
/// `ran_at` is the run's start as the webview shows it (the person's own
/// locale); the page escapes it and prints it as given, and blank falls
/// back to the run's start in UTC.
pub fn write_report_at(
    offered: bool,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    run_id: &str,
    ran_at: &str,
) -> Result<std::path::PathBuf, String> {
    write_report_themed(offered, root, organization, project, run_id, ran_at, &crate::webtheme::PagePalette::default())
}

/// [`write_report_at`], in the app's own colours (`palette`). The report
/// also reads the environment's recent runs for its trends and history.
pub fn write_report_themed(
    offered: bool,
    root: &std::path::Path,
    organization: &str,
    project: &str,
    run_id: &str,
    ran_at: &str,
    palette: &crate::webtheme::PagePalette,
) -> Result<std::path::PathBuf, String> {
    crate::modules::require(crate::modules::Module::AutoRun, offered)?;
    if !safe_run_id(run_id) {
        return Err(format!("run id {run_id:?} is not a safe filename"));
    }
    let run = store::load_run(root, run_id)?.ok_or_else(|| REPORT_RUN_GONE.to_string())?;
    let scripts: Vec<CaseScript> = run
        .cases
        .iter()
        .filter_map(|c| store::load_script(root, c.case_id).ok().flatten())
        .collect();
    // The project's components, so an action one ran is named as it
    // expands. A file that does not read leaves those actions named by
    // their component only.
    let components = crate::autorun::components::load_components(root, organization, project).unwrap_or_default();
    let divergences = crate::autorun::divergences::load(root, organization, project).unwrap_or_default();
    let all_runs = store::list_runs(root);
    let flaky_marked = store::flaky_marked(root);
    let html = crate::autorun::report::build_smart(
        &run,
        &scripts,
        &components,
        ran_at,
        &|name| store::shot_exists(root, name),
        &|name| store::download_size(root, run_id, name),
        &crate::autorun::report::ReportExtras { divergences: &divergences },
        &crate::autorun::report::TrendInput { runs: &all_runs, flaky_marked: &flaky_marked },
        palette,
    );
    let dir = store::reports_dir(root);
    let path = dir.join(format!("{run_id}.html"));
    // Both through the switch guard: a report for a run of an environment
    // that is no longer the active one must not recreate its folder.
    let refusal = |e: &str| (e == crate::autorun::roots::ENVIRONMENT_SWITCHED).then(|| e.to_string());
    crate::autorun::roots::create_dir_all(root, &dir).map_err(|e| {
        crate::applog::warn(format!("auto run report: the reports folder could not be made: {e}"));
        refusal(&e.to_string()).unwrap_or_else(|| REPORT_NOT_WRITTEN.to_string())
    })?;
    crate::autorun::roots::write_file(root, &path, &html).map_err(|e| {
        crate::applog::warn(format!("auto run report for {run_id} could not be written: {e}"));
        refusal(&e).unwrap_or_else(|| REPORT_NOT_WRITTEN.to_string())
    })?;
    crate::applog::info(format!("auto run report for {run_id} written"));
    Ok(path)
}

/// Said when the report page could not be written to disk.
pub const REPORT_NOT_WRITTEN: &str = "the report could not be written - see Settings, Logs";

/// Said when the browser could not be asked to open the report.
pub const REPORT_NOT_OPENED: &str = "the report could not be opened in your browser - see Settings, Logs";

/// Writes one run's report and opens it in the default browser. `ran_at` is
/// the run's start time as the webview shows it. Async, with
/// the write on a blocking thread: reading a run's scripts and writing the
/// page must not hold the main thread, which would freeze the window.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_open_report(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    run_id: String,
    ran_at: String,
    palette: crate::webtheme::PagePalette,
) -> Result<(), String> {
    let offered = crate::modules::on(crate::modules::Module::AutoRun);
    let root = root(&app)?;
    let path = tauri::async_runtime::spawn_blocking(move || {
        write_report_themed(offered, &root, &organization, &project, &run_id, &ran_at, &palette)
    })
        .await
        .map_err(|e| {
            crate::applog::warn(format!("auto run report: the writer stopped: {e}"));
            REPORT_NOT_WRITTEN.to_string()
        })??;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| {
        crate::applog::warn(format!("the auto run report could not be opened: {e}"));
        REPORT_NOT_OPENED.to_string()
    })
}

/// The pure half of [`auto_run_open_download`]: the one path Open may hand
/// to the default app, a plain name in the run's own download folder
/// (`store::download_file`). "Is Auto Test on" is passed in, as the
/// report takes it.
pub fn download_path_at(
    offered: bool,
    root: &std::path::Path,
    run_id: &str,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    crate::modules::require(crate::modules::Module::AutoRun, offered)?;
    store::download_file(root, run_id, name)
}

/// The pure half of [`auto_run_download_sizes`].
pub fn download_sizes_at(
    offered: bool,
    root: &std::path::Path,
    run_id: &str,
) -> Result<Vec<crate::autorun::DownloadFile>, String> {
    crate::modules::require(crate::modules::Module::AutoRun, offered)?;
    Ok(store::download_files(root, run_id))
}

/// Said when the default app could not be asked to open a download.
pub const DOWNLOAD_NOT_OPENED: &str = "the file could not be opened - see Settings, Logs";

/// Opens one of a run's downloads with the system's default app. Only a
/// plain name in that run's own download folder is opened; anything else
/// is refused with `that file is not one of this run's downloads`.
#[tauri::command]
#[specta::specta]
pub fn auto_run_open_download(app: tauri::AppHandle, run_id: String, name: String) -> Result<(), String> {
    let path = download_path_at(crate::modules::on(crate::modules::Module::AutoRun), &root(&app)?, &run_id, &name)?;
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| {
        crate::applog::warn(format!("a run's download could not be opened: {e}"));
        DOWNLOAD_NOT_OPENED.to_string()
    })
}

/// The files in a run's download folder with their sizes, read from disk
/// now: a name the run recorded that is missing here is a file that is no
/// longer on this machine.
#[tauri::command(async)]
#[specta::specta]
pub fn auto_run_download_sizes(
    app: tauri::AppHandle,
    run_id: String,
) -> Result<Vec<crate::autorun::DownloadFile>, String> {
    download_sizes_at(crate::modules::on(crate::modules::Module::AutoRun), &root(&app)?, &run_id)
}

/// A run id the frontend can stamp on a new session.
#[tauri::command]
#[specta::specta]
pub fn auto_run_new_id() -> String {
    store::new_run_id()
}

/// Both `auto_run_clear_scripts` and `auto_run_clear_runs` refuse while a
/// run is going - an unattended run reads scripts as it goes, and a
/// supervised session writes them (Script) and reads them back (Run) - so
/// "clear" during either would race a job already using the very files it
/// is about to remove. The sentences match the ones `auto_run_open_browser`
/// and `auto_run_replay` already use for the same two exclusions, so a
/// person who has seen one has seen both.
///
/// `pub` rather than crate-private so a test can exercise the guard
/// directly - it takes no `AppHandle`, and building a real supervised
/// browser session just to see this message would be much more test than
/// the message deserves.
pub async fn refuse_while_a_run_is_going() -> Result<(), String> {
    if crate::commands::autorun_replay::replay_is_running() {
        return Err(crate::autorun::sign_in_check::going_sentence("an unattended run is going - wait for it, or stop it first"));
    }
    if let Some(busy) = open_session_refusal_any().await {
        return Err(busy);
    }
    Ok(())
}

/// Remove the named cases' scripts from this machine, for the "Clear
/// scripts" button on the (development-only) Auto Test toolbar. Nothing in
/// Azure DevOps is touched - scripts never lived there.
///
/// Returns `u32`, not the `usize` `store::clear_scripts` itself returns -
/// specta refuses to export `usize` to TypeScript at all ("BigInt-style
/// types... to avoid precision loss"), and a count of files removed from a
/// handful of cases never comes close to needing 64 bits.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_clear_scripts(app: tauri::AppHandle, case_ids: Vec<i32>, environment: String) -> Result<u32, String> {
    refuse_while_a_run_is_going().await?;
    clear_scripts_shown(&root(&app)?, &case_ids, &environment)
}

/// The removal of `auto_run_clear_scripts`: the scripts the person was
/// looking at, or nothing.
pub fn clear_scripts_shown(root: &std::path::Path, case_ids: &[i32], environment: &str) -> Result<u32, String> {
    change_shown(root, environment, || Ok(store::clear_scripts(root, case_ids)? as u32))
}

/// Remove every saved run and screenshot from this machine, for the
/// "Clear results" button on the (development-only) Auto Test toolbar.
/// Runs already sent to Azure DevOps are removed too - the record there
/// is the durable one, and the confirm the screen shows says so.
///
/// Returns `u32` for the same reason `auto_run_clear_scripts` does.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_clear_runs(app: tauri::AppHandle, environment: String) -> Result<u32, String> {
    refuse_while_a_run_is_going().await?;
    clear_runs_shown(&root(&app)?, &environment)
}

/// The removal of `auto_run_clear_runs`: the runs the person was looking at,
/// or nothing.
pub fn clear_runs_shown(root: &std::path::Path, environment: &str) -> Result<u32, String> {
    change_shown(root, environment, || Ok(store::clear_runs(root)? as u32))
}
