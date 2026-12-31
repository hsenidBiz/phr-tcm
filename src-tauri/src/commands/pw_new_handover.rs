//! Export and Sync for the new Playwright repo: where each case stands,
//! writing the hand-over files, and opening their folder. Each takes the
//! saved new folder only (`chosen_new`, which also refuses while the
//! Playwright module is off).

use super::autorun::{case_changes_at, script_here};
use super::pw_new_repo::chosen_new;
use crate::ado::{AdoClient, AdoError};
use crate::autorun::case_change::{CaseChanges, CaseNow};
use crate::autorun::seen_check::legacy_scripts_count;
use crate::pw_repo::new_repo::handover::prepare::{self, PrepareResult};
use crate::pw_repo::new_repo::handover::states::{self, NewSyncRow};
use crate::pw_repo::new_repo::handover::write;
use crate::skills::workspace::join_no_links;
use std::path::Path;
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

/// Which of `cases` changed since their scripts were written, as Auto Test
/// tells it (`autorun::case_changes_at`), and of which that cannot be told:
/// a script too old to hold its case's hashes and not read here.
pub async fn case_changes(
    client: Option<&AdoClient>,
    root: &Path,
    org: &str,
    project: &str,
    cases: &[CaseNow],
    preconditions_ref: Option<&str>,
) -> CaseChanges {
    let mut found = case_changes_at(client, root, org, project, cases, preconditions_ref).await;
    let legacy = legacy_scripts_count(root, org, project);
    for case in cases {
        // A script not counted as this organisation's was not judged at all.
        if script_here(root, org, legacy, case.id).is_none() && !found.unread.contains(&case.id) {
            found.unread.push(case.id);
        }
    }
    found
}

/// The first of `ids` that Azure DevOps says it does not have, each asked for
/// alone: one deleted case fails a read of many without naming itself.
pub async fn missing_case(client: &AdoClient, org: &str, ids: &[i32]) -> Option<i32> {
    for &id in ids {
        match client.get_test_cases_by_ids(org, &[id], None, None).await {
            Ok(found) if found.is_empty() => return Some(id),
            Ok(_) => {}
            Err(AdoError::NotFound) => return Some(id),
            // Signed out or offline: the first answer stands.
            Err(_) => return None,
        }
    }
    None
}

/// Why a read of `ids` failed, as the person is told it. Only a not-found
/// answer is followed by asking for the cases one by one.
pub async fn why_unread(client: &AdoClient, org: &str, ids: &[i32], error: AdoError) -> String {
    let said = error.user_text();
    if !matches!(error, AdoError::NotFound) {
        return said;
    }
    missing_case(client, org, ids).await.map_or(said, not_found)
}

pub fn not_found(id: i32) -> String {
    format!("Case {id} could not be found in Azure DevOps. It may have been deleted. Leave it out and prepare again.")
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
    let asked = clone;
    let clone = chosen_new(&asked)?;
    let root = super::pw_export::export_root(&app)?;
    if case_ids.is_empty() {
        return Ok(PrepareResult { cases: Vec::new(), record_error: None });
    }
    // Refused before any request is made.
    prepare::check_repo(&clone)?;
    let dir = super::pw_export::sync_dir(&app)?;
    let store = secrets.0.clone();
    let token = crate::state::get_fresh_token(&app).await.map_err(|e| e.user_text())?;
    let client = AdoClient::new(token);
    let read = super::pw_export::read_cases_from(
        &client,
        &org,
        &project,
        &case_ids,
        module_ref.as_deref(),
        preconditions_ref.as_deref(),
    )
    .await;
    let (docs, now) = match read {
        Ok(read) => read,
        Err(why) => return Err(why_unread(&client, &org, &case_ids, why).await),
    };
    let cases: Vec<CaseNow> = now.into_values().collect();
    let changes = case_changes(Some(&client), &root, &org, &project, &cases, preconditions_ref.as_deref()).await;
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
            changes: &changes,
            databases: &databases,
            still_chosen: &|| chosen_new(&asked).map(drop),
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
    let folder = join_no_links(&root, &write::FOLDER).map_err(|_| write::LINKED.to_string())?;
    if !folder.is_dir() {
        return Err(NOTHING_PREPARED.to_string());
    }
    tauri_plugin_opener::open_path(&folder, None::<&str>).map_err(|_| {
        crate::applog::warn("pw-repo: the hand-over folder could not be opened");
        NOT_OPENED.to_string()
    })
}
