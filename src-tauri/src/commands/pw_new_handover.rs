//! Export and Sync for the new Playwright repo: where each case stands,
//! writing the hand-over files, and opening their folder. Each takes the
//! saved new folder only (`chosen_new`, which also refuses while the
//! Playwright module is off).

use super::pw_new_repo::chosen_new;
use crate::pw_repo::new_repo::handover::prepare::{self, PrepareResult};
use crate::pw_repo::new_repo::handover::states::{self, NewSyncRow};
use crate::skills::workspace::join_no_links;
use tauri::State;

pub const NOTHING_PREPARED: &str = "Nothing has been prepared yet.";
pub const NOT_OPENED: &str = "The folder could not be opened.";
const STOPPED: &str = "That could not be finished. Try again.";

/// Where each case stands (`handover::states`): `case_ids` for those cases,
/// none for every case with a script or a hand-over. Reads only.
#[tauri::command]
#[specta::specta]
pub async fn pw_new_sync_states(
    app: tauri::AppHandle,
    clone: String,
    org: String,
    project: String,
    case_ids: Option<Vec<i32>>,
) -> Result<Vec<NewSyncRow>, String> {
    let _t = crate::pw_repo::timed("pw_new_sync_states");
    let clone = chosen_new(&clone)?;
    let root = super::pw_export::export_root(&app)?;
    let dir = super::pw_export::sync_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || states::states(&root, &dir, &clone, &org, &project, case_ids.as_deref()))
        .await
        .map_err(|_| STOPPED.to_string())?
}

/// Writes the hand-over file of each case into the repo, all or none, after
/// reading the cases from Azure DevOps (read-only).
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn pw_new_prepare(
    app: tauri::AppHandle,
    secrets: State<'_, crate::db::DbSecrets>,
    clone: String,
    org: String,
    project: String,
    case_ids: Vec<i32>,
    module_ref: Option<String>,
    preconditions_ref: Option<String>,
) -> Result<PrepareResult, String> {
    let _t = crate::pw_repo::timed("pw_new_prepare");
    let clone = chosen_new(&clone)?;
    let root = super::pw_export::export_root(&app)?;
    if case_ids.is_empty() {
        return Ok(PrepareResult { cases: Vec::new(), record_error: None });
    }
    // Refused before any request is made.
    prepare::check_repo(&clone)?;
    let dir = super::pw_export::sync_dir(&app)?;
    let store = secrets.0.clone();
    let (docs, now) = super::pw_export::read_cases(
        &app,
        &org,
        &project,
        &case_ids,
        module_ref.as_deref(),
        preconditions_ref.as_deref(),
    )
    .await?;
    tauri::async_runtime::spawn_blocking(move || {
        let databases = crate::db::credentials::databases(store.as_ref());
        prepare::prepare(&prepare::Request {
            root: &root,
            dir: &dir,
            clone: &clone,
            org: &org,
            project: &project,
            case_ids: &case_ids,
            docs: &docs,
            now: &now,
            databases: &databases,
        })
    })
    .await
    .map_err(|_| STOPPED.to_string())?
}

/// Opens the folder of the hand-over files.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_new_open_handover(clone: String) -> Result<(), String> {
    let root = chosen_new(&clone)?;
    let folder = join_no_links(&root, &prepare::FOLDER).map_err(|_| prepare::LINKED.to_string())?;
    if !folder.is_dir() {
        return Err(NOTHING_PREPARED.to_string());
    }
    tauri_plugin_opener::open_path(&folder, None::<&str>).map_err(|_| {
        crate::applog::warn("pw-repo: the hand-over folder could not be opened");
        NOT_OPENED.to_string()
    })
}
