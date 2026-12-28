//! Small cross-cutting commands: liveness ping, updater, ambient audio.

use tauri::Manager;

use crate::{audio, updater};

#[tauri::command]
#[specta::specta]
pub fn ping(msg: String) -> String {
    format!("pong: {msg}")
}

/// How hard the app is allowed to hit Azure DevOps: "full" | "balanced" |
/// "gentle". The limit ADO enforces is per USER, so the app shares one
/// budget with the same person's browser - this lets them hand some back.
/// Applied process-wide; the frontend calls it at startup and on change.
#[tauri::command]
#[specta::specta]
/// Returns the resulting gap in ms (u32: specta forbids u64 across IPC).
pub fn set_ado_rate_level(level: String) -> u32 {
    crate::ado::throttle::set_level(&level);
    let ms = crate::ado::throttle::current_interval_ms();
    crate::applog::info(format!("Azure DevOps request rate set to '{level}' ({ms} ms gap)"));
    ms as u32
}

/// The app's own recent log lines, newest last - shown in Settings so a
/// bug report can carry what the app actually did.
#[tauri::command]
#[specta::specta]
pub fn app_logs(limit: u32) -> Vec<crate::applog::LogLine> {
    crate::applog::recent(limit.clamp(1, 2000) as usize)
}

/// Folder holding the daily log files, for "Open log folder".
#[tauri::command]
#[specta::specta]
pub fn app_log_dir() -> String {
    crate::applog::directory()
}

/// Open the log folder in the file explorer. From Rust, like every other
/// path the app opens: the webview's opener permission is `opener:default`,
/// which covers URLs and "reveal", not `open_path` - so the frontend
/// calling the plugin directly was refused, and the button did nothing.
#[tauri::command]
#[specta::specta]
pub fn open_app_log_dir() -> Result<(), String> {
    let dir = crate::applog::directory();
    if dir.is_empty() {
        return Err("The log folder is not set up yet.".into());
    }
    tauri_plugin_opener::open_path(&dir, None::<&str>).map_err(|e| {
        crate::applog::warn(format!("open log folder failed: {e}"));
        "Could not open the log folder.".to_string()
    })
}

/// Open the activity folder - the full DB (and, later, API) statement
/// trail `activity_log` writes, kept apart from the app log's own daily
/// files. Same reasoning as `open_app_log_dir`: only Rust can `open_path`.
#[tauri::command]
#[specta::specta]
pub fn open_activity_log_dir() -> Result<(), String> {
    let Some(dir) = crate::activity_log::directory() else {
        return Err("The activity folder is not set up yet.".into());
    };
    tauri_plugin_opener::open_path(&dir, None::<&str>).map_err(|e| {
        crate::applog::warn(format!("open activity folder failed: {e}"));
        "Could not open the activity folder.".to_string()
    })
}

/// Non-blocking update check; Some(version) when a newer build is published.
#[tauri::command]
#[specta::specta]
pub async fn check_update(app: tauri::AppHandle) -> updater::UpdateStatus {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        // The launch check and the hourly one are also when the generated
        // agent files catch up with the Playwright repo's rules.
        crate::commands::modules::resync_agents(&app);
        let running = app.package_info().version.to_string();
        // Did the LAST "Restart to update" actually land? The apply runs
        // after that process died, so this launch is the first thing that
        // can compare where it aimed against where we are.
        let failed_attempt = app
            .path()
            .app_data_dir()
            .ok()
            .and_then(|dir| updater::failed_attempt(&dir, &running));
        let state = app.state::<updater::UpdateState>();
        let beta = crate::app_settings::current().beta_updates;
        updater::UpdateStatus { failed_attempt, ..updater::check(&state, beta) }
    })
    .await
    .unwrap_or_else(|e| updater::UpdateStatus {
        blocked: Some(format!("The update check did not run: {e}")),
        ..Default::default()
    })
}

/// Download the pending update and restart into it, streaming
/// `UpdateProgress` so the banner can show how much is left.
///
/// Velopack's `apply_updates_and_restart` ends in `std::process::exit`,
/// which skips the tao event loop entirely - `close_autorun_on_exit`
/// (lib.rs) never runs. Auto Test's browsers are closed here instead,
/// before the restart, under the same bound as the exit hook.
#[tauri::command]
#[specta::specta]
pub async fn apply_update(app: tauri::AppHandle) -> Result<(), String> {
    if tokio::time::timeout(std::time::Duration::from_secs(3), crate::commands::autorun::close_autorun_browsers())
        .await
        .is_err()
    {
        crate::applog::warn("Auto Test's browsers were still closing when the update restarted the app");
    }
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let emitter = app.clone();
        let data_dir = app.path().app_data_dir().ok();
        let state = app.state::<updater::UpdateState>();
        let beta = crate::app_settings::current().beta_updates;
        updater::download_and_apply(&state, data_dir, beta, move |p| {
            use tauri_specta::Event as _;
            let _ = crate::events::UpdateProgress {
                percent: p.percent as i32,
                downloaded: p.downloaded as f64,
                total: p.total as f64,
            }
            .emit(&emitter);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Start streaming AudioSpectrum events from system-audio loopback (the
/// flask equalizer rings). No-op if already running; failures are silent by
/// design - the feature is decorative.
#[tauri::command]
#[specta::specta]
pub fn audio_capture_start(app: tauri::AppHandle) -> Result<(), String> {
    audio::start(app)
}

/// Stop the AudioSpectrum stream (last UI subscriber unmounted).
#[tauri::command]
#[specta::specta]
pub fn audio_capture_stop() {
    audio::stop();
}

/// Start the background check for newly assigned work items. Idempotent:
/// the first call arms the loop, later calls only update the scope it
/// polls, so switching project doesn't spawn a second task.
#[tauri::command]
#[specta::specta]
pub fn watch_assigned_work(
    app: tauri::AppHandle,
    organization: String,
    project: String,
) -> Result<(), String> {
    arm_assigned_watch(app, WatchScope::Project { org: organization, project });
    Ok(())
}

/// The same watch across every project: one baseline for the organization,
/// seeded from the home project's (see `assigned_watch::check_once_all`).
/// Shares the one loop with `watch_assigned_work`, so whichever was called
/// last decides what the next round checks.
#[tauri::command]
#[specta::specta]
pub fn watch_assigned_work_all(
    app: tauri::AppHandle,
    organization: String,
    home_project: String,
) -> Result<(), String> {
    arm_assigned_watch(app, WatchScope::All { org: organization, home: home_project });
    Ok(())
}

/// What the one assigned-work loop checks on its next round.
#[derive(Clone)]
enum WatchScope {
    Project { org: String, project: String },
    All { org: String, home: String },
}

static ASSIGNED_SCOPE: std::sync::Mutex<Option<WatchScope>> = std::sync::Mutex::new(None);
static ASSIGNED_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set the scope the loop polls, and start the loop if this is the first
/// call. Later calls only change the scope, so switching project or turning
/// the all-projects switch never spawns a second task.
fn arm_assigned_watch(app: tauri::AppHandle, scope: WatchScope) {
    use tauri_specta::Event;

    *ASSIGNED_SCOPE.lock().unwrap() = Some(scope);
    if ASSIGNED_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return; // already running against the new scope
    }

    tauri::async_runtime::spawn(async move {
        // Whether the poll before this one failed: an outage is logged once.
        let mut failing = false;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(
                crate::assigned_watch::POLL_SECS,
            ))
            .await;
            let Some(scope) = ASSIGNED_SCOPE.lock().unwrap().clone() else {
                continue;
            };
            // Not signed in yet, or the token expired - skip this round
            // rather than nagging; the next one will pick it up.
            let Ok(token) = crate::state::get_fresh_token(&app).await else {
                continue;
            };
            let client = crate::ado::AdoClient::new(token);
            let checked = match &scope {
                WatchScope::Project { org, project } => {
                    crate::assigned_watch::check_once(&client, org, project).await
                }
                WatchScope::All { org, home } => {
                    crate::assigned_watch::check_once_all(&client, org, home).await
                }
            };
            if let Some((level, line)) = crate::assigned_watch::outage_line(failing, &checked) {
                match level {
                    crate::assigned_watch::OutageLevel::Warn => crate::applog::warn(line),
                    crate::assigned_watch::OutageLevel::Info => crate::applog::info(line),
                }
            }
            failing = checked.is_err();
            match checked {
                Ok(items) if !items.is_empty() => {
                    crate::applog::info(format!(
                        "{} work item(s) newly assigned",
                        items.len()
                    ));
                    let _ = crate::events::WorkAssigned { items }.emit(&app);
                }
                Ok(_) | Err(_) => {}
            }
        }
    });
}

/// Frontend UI breadcrumbs - navigation, button clicks - into the same
/// rolling app log the bug report ships, so "what did you do before it
/// broke" answers itself from the report. Length-capped: the log is a
/// diagnostic trail, not a keylogger, and callers only send control names.
#[tauri::command]
#[specta::specta]
pub fn log_ui(message: String) {
    let msg: String = message.chars().take(200).collect();
    crate::applog::info(format!("[ui] {msg}"));
}

/// Prepare a bug report about THIS app: scrub the log, write it out, and
/// build a prefilled GitHub issue for the reporter to review and submit.
///
/// Nothing is posted here. The reporter sees the body first, which is the
/// point - the log is theirs to check before it goes anywhere public - and
/// it means the app needs no GitHub credential of any kind.
#[tauri::command(async)]
#[specta::specta]
pub fn prepare_bug_report(
    app: tauri::AppHandle,
    title: String,
    description: String,
    organization: String,
    project: String,
) -> Result<crate::bugreport::BugReport, String> {
    let raw = crate::applog::recent(6000)
        .iter()
        .map(|l| format!("{} [{}] {}", l.at, l.level.to_uppercase(), l.message))
        .collect::<Vec<_>>()
        .join("\n");
    let scrubbed = crate::bugreport::scrub(&raw, &organization, &project);

    // Written beside the daily logs, so "Open log folder" reaches it too.
    let dir = if crate::applog::directory().is_empty() {
        std::env::temp_dir()
    } else {
        std::path::PathBuf::from(crate::applog::directory())
    };
    let name = format!("tcm-bug-report-{}.log", std::process::id());
    let path = dir.join(&name);
    std::fs::write(&path, &scrubbed).map_err(|e| format!("could not write the log: {e}"))?;

    let (excerpt, truncated) = crate::bugreport::excerpt(&scrubbed);
    let version = app.package_info().version.to_string();
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let body = crate::bugreport::body(&description, &version, &os, &excerpt, truncated, &name);
    crate::applog::info("Prepared a bug report");
    Ok(crate::bugreport::BugReport {
        url: crate::bugreport::issue_url(&crate::bugreport::effective_title(&title, &description), &body),
        log_path: path.to_string_lossy().to_string(),
        truncated,
    })
}

/// Whether this machine's optional extras are on (see `crate::extras`).
#[tauri::command]
#[specta::specta]
pub fn get_extras_unlocked() -> bool {
    crate::extras::unlocked()
}

/// Turn this machine's optional extras on or off. The raw reason goes to
/// the log; the person gets a sentence they can act on.
#[tauri::command]
#[specta::specta]
pub async fn set_extras_unlocked(app: tauri::AppHandle, unlocked: bool) -> Result<(), String> {
    let before = crate::modules::current();
    crate::extras::set_unlocked(unlocked).map_err(|e| {
        crate::applog::warn(format!("could not save the extras setting: {e}"));
        "Could not save this setting. The app log in Settings has the details.".to_string()
    })?;
    // What is offered can change with the switch: hear it as a module switch
    // is, with the files written off the main thread.
    if crate::modules::current() != before {
        if let Err(e) =
            tauri::async_runtime::spawn_blocking(move || crate::commands::modules::resync_commands(&app)).await
        {
            crate::applog::warn(format!("re-syncing the AI tools' files stopped early: {e}"));
        }
    }
    Ok(())
}

/// Open the "How To Use" guide in the default browser - Settings' "How To
/// Use" button. Opens the downloaded guide (`help/<installed folder>/`,
/// adopting an older install's guide first), or says to download it when
/// there is none. A development build opens the repository's copy.
#[tauri::command]
#[specta::specta]
pub async fn open_help(app: tauri::AppHandle) -> Result<(), String> {
    if crate::ai_tools::dev_build() {
        return crate::help::open_guide(std::path::Path::new(crate::help::DEV_INDEX));
    }
    let help_root = crate::commands::guide::help_root(&app).ok_or_else(|| crate::help::OPEN_ERROR.to_string())?;
    let index = crate::guide::installed_index(&help_root).ok_or_else(|| crate::guide::NOT_DOWNLOADED.to_string())?;
    crate::help::open_guide(&index)
}

/// Whether the Boards route probe may run, and the refusal when it may
/// not. Takes `dev` rather than reading `cfg!(debug_assertions)` itself,
/// the way `ai_tools` does: the one reader of that flag is
/// `ai_tools::dev_build()`, and a gate that takes a bool can be tested
/// for both answers without a release build.
pub fn probe_allowed(dev: bool) -> Result<(), String> {
    if dev {
        Ok(())
    } else {
        Err("The Boards suite route probe runs only in a development build.".into())
    }
}

/// Take the Boards fallback route once, by hand, and say what it
/// answered. Development builds only.
///
/// The route's request body was never observed - the page blocks
/// cross-origin reads of its script bundles - so its field names are
/// inferred from a sibling call (design §4.1). Until this has answered
/// 200 once, against a PBI that has no requirement suite yet, the
/// fallback in `submit_queue` is an educated guess. This is how the guess
/// gets checked without uploading anything: one PBI, one test case that
/// already exists, one report. `probe_report` says what the answer means
/// for the next edit.
#[tauri::command]
#[specta::specta]
pub async fn dev_probe_boards_suite(
    app: tauri::AppHandle,
    organization: String,
    project: String,
    pbi_id: i32,
    case_id: i32,
    plan_id: i32,
) -> Result<String, String> {
    // A shipped build has no business calling an undocumented endpoint on
    // purpose, and the dev panel that calls this is compiled out of one
    // anyway - this is the second lock on the same door.
    probe_allowed(crate::ai_tools::dev_build())?;
    let token = crate::state::get_fresh_token(&app)
        .await
        .map_err(|e| e.to_string())?;
    let client = crate::ado::AdoClient::new(token);
    // The same area the upload would pass: it is what picks the team the
    // route runs as, so probing with anything else would probe a
    // different call.
    let (area, _iteration) = client
        .get_work_item_paths(&organization, &project, pbi_id)
        .await
        .map_err(|e| format!("could not read the area path of #{pbi_id}: {e}"))?;
    let out = client
        .boards_fallback(&organization, &project, pbi_id, &area, plan_id, &[case_id])
        .await;
    let report = crate::ado_testplan::boards::probe_report(&out);
    crate::applog::info(format!("boards suite route probe: {report}"));
    Ok(report)
}

/// Export everything the app remembers on this machine - the webview's
/// `tcm-v2-*` localStorage (handed in by the frontend, which is the only
/// side that can read it) plus the disk stores under `app_data_dir` - into
/// one JSON file the user can carry to another laptop. Credentials never
/// travel: sign-in tokens are memory-only and outside the exported roots.
#[tauri::command]
#[specta::specta]
pub async fn export_app_backup(
    app: tauri::AppHandle,
    local_storage: std::collections::BTreeMap<String, String>,
    path: String,
) -> Result<crate::backup::ExportSummary, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let version = app.package_info().version.to_string();
    // Reading every file and writing one big one: on a blocking thread.
    tauri::async_runtime::spawn_blocking(move || {
        // The cache writes behind its callers: put its last changes on disk
        // before cache.json is read into the backup.
        crate::cache::flush();
        let (files, skipped) = crate::backup::collect_files(&data_dir);
        let exported_at = crate::applog::stamp();
        let keys = local_storage.len() as u32;
        let n_files = files.len() as u32;
        let doc = crate::backup::build_doc(&version, &exported_at, local_storage, files);
        crate::backup::write_doc(&doc, std::path::Path::new(&path))?;
        crate::applog::info(format!(
            "Exported a backup to {path} ({keys} setting(s), {n_files} file(s))"
        ));
        Ok(crate::backup::ExportSummary { path, keys, files: n_files, skipped })
    })
    .await
    .map_err(|e| format!("the backup could not be made: {e}"))?
}

/// What importing a backup file would do, for the confirmation: whether it
/// is from before each environment had its own Auto Test data, and which
/// environments' data it would then replace. Writes nothing.
#[tauri::command]
#[specta::specta]
pub async fn preview_app_backup(app: tauri::AppHandle, path: String) -> Result<crate::backup::BackupPreview, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let doc = crate::backup::read_doc(std::path::Path::new(&path))?;
        crate::backup::preview(&data_dir, &doc)
    })
    .await
    .map_err(|e| format!("the backup could not be read: {e}"))?
}

/// Read a backup file, restore its disk half, and hand the localStorage
/// half back to the frontend to apply (only the webview can write it).
/// The frontend reloads afterwards so every screen re-reads its state.
///
/// Refused while anything records, runs or holds a browser, as a switch is
/// (an import changes the very folders those work in). The Playwright
/// records lock then the switch lock are held for the whole restore, and
/// the active environment is selected again from disk, and the bridge moved
/// to it, before they are let go.
#[tauri::command]
#[specta::specta]
pub async fn import_app_backup(
    app: tauri::AppHandle,
    secrets: tauri::State<'_, crate::db::credentials::DbSecrets>,
    path: String,
) -> Result<crate::backup::BackupImportResult, String> {
    use crate::commands::environments as envs;
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    // Reading one big file: on a blocking thread, before any guard is taken.
    let doc = {
        let path = path.clone();
        tauri::async_runtime::spawn_blocking(move || crate::backup::read_doc(std::path::Path::new(&path)))
            .await
            .map_err(|e| format!("the backup could not be restored: {e}"))??
    };
    let bridge = crate::commands::ai_bridge::running_bridge(&app);
    // The same guards a switch takes, in the same order.
    let _opening = crate::commands::autorun_slots::opening().write().await;
    let slots = crate::commands::autorun::lock_every_slot().await;
    if slots.busy {
        return Err(envs::SWITCH_BUSY.to_string());
    }
    envs::refuse_switch(slots.any_open())?;
    let _run_slot = crate::api_templates::runner::claim().ok_or_else(|| envs::SWITCH_TEMPLATE_RUNNING.to_string())?;

    let store = secrets.0.clone();
    let for_work = bridge.clone();
    let (restored, settled, doc) = tauri::async_runtime::spawn_blocking(move || {
        let restored = (|| {
            std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
            // Records, then switch: the order every other holder takes.
            let _records = crate::pw_export::mapping::records_lock().lock().unwrap_or_else(|e| e.into_inner());
            let held = crate::autorun::roots::switch_lock().write().unwrap_or_else(|e| e.into_inner());
            let restored = crate::backup::restore_files_held(&held, &data_dir, &doc.files);
            // Whatever the restore did, the app must name the same
            // environment as the files do: the list may have been replaced
            // before a later file failed.
            let settled = envs::settle_after_import(
                &data_dir.join("autorun"),
                &*store,
                for_work.as_deref().map(|b| &b.ctx),
            );
            // The hold on the bridge's writes is let go by the caller, after
            // the locks: only its release is left to do.
            Ok::<_, String>((restored, settled))
        })();
        (restored, doc)
    })
    .await
    .map_err(|e| format!("the backup could not be restored: {e}"))
    .map(|(r, doc)| match r {
        Ok((restored, settled)) => (restored, settled, doc),
        Err(e) => (Err(e), Ok(None), doc),
    })?;
    // The hold `settle_after_import` took on the bridge ends here, however
    // the import ended.
    let _release = match &settled {
        Ok(Some((_, true))) => Some(crate::commands::ai_bridge::HeldWrites(bridge.as_deref().map(|b| &b.ctx))),
        _ => None,
    };
    // Every open screen reads the active environment's data again.
    if let Ok(Some((id, _))) = &settled {
        use tauri_specta::Event as _;
        let _ = crate::events::AutorunEnvironmentChanged { env_id: id.clone(), by_assistant: None, allow_failed: Vec::new() }.emit(&app);
    }
    let files_restored = restored?;
    if let Err(e) = settled {
        crate::applog::warn(format!("Backup import: the app could not be moved to the imported environment: {e}"));
        return Err("the backup was restored, but the app could not switch to its environment - restart the app".to_string());
    }
    crate::applog::info(format!(
        "Imported a backup (made {} by version {}; {} setting(s), {files_restored} file(s))",
        doc.exported_at, doc.app_version, doc.local_storage.len()
    ));
    Ok(crate::backup::BackupImportResult {
        local_storage: doc.local_storage,
        files_restored,
        exported_at: doc.exported_at,
        app_version: doc.app_version,
    })
}
