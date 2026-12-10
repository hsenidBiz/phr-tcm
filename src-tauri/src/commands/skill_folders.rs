//! Adding, removing and switching the folders the test case generation skill
//! is set up for. Each change is saved, then the folder's skill commands and
//! TCM's tools follow (`skill_folder_sync`).

use crate::app_settings::{self, AppSettings};
use crate::skill_folders::{changed, current, FolderChange};

pub const SAVE_FAILED: &str = "The skill folders could not be saved. Settings → Logs has the details.";
pub const FILES_FAILED: &str = "The skill folder was saved, but its commands could not be updated. Settings → Logs has the details.";

/// Add a folder (or switch an existing entry back on).
#[tauri::command]
#[specta::specta]
pub async fn skill_folders_add(app: tauri::AppHandle, path: String) -> Result<AppSettings, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    change_folders(app, FolderChange::Add(path)).await
}

/// Take a folder off the list.
#[tauri::command]
#[specta::specta]
pub async fn skill_folders_remove(app: tauri::AppHandle, path: String) -> Result<AppSettings, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    change_folders(app, FolderChange::Remove(path)).await
}

/// Switch a listed folder on or off.
#[tauri::command]
#[specta::specta]
pub async fn skill_folders_set_enabled(app: tauri::AppHandle, path: String, on: bool) -> Result<AppSettings, String> {
    crate::experimental::require()?;
    super::ai_tools::not_in_dev()?;
    change_folders(app, FolderChange::SetEnabled(path, on)).await
}

async fn change_folders(app: tauri::AppHandle, change: FolderChange) -> Result<AppSettings, String> {
    use tauri::Manager;
    let before = current();
    let after = changed(&before, &change, &super::ai_tools::home_dir())?;
    let saved = app_settings::update(|s| s.skill_folders = after.clone()).map_err(|_| {
        crate::applog::warn("saving the skill folders failed".to_string());
        SAVE_FAILED.to_string()
    })?;

    // The bridge's disabled tools, copied out; nothing when it is not running.
    let mut effective: Option<Vec<String>> = None;
    let handle = app.state::<crate::commands::ai_bridge::BridgeHandle>();
    super::modules::resync_commands_with(&handle, |_, d, _| {
        effective = Some(crate::ai_tools::effective_disabled(d));
    });

    let job = tauri::async_runtime::spawn_blocking(move || {
        super::skill_folder_sync::apply_change(&before, &after, effective.as_deref(), &super::ai_tools::register_tools_in_skill_folder)
    });
    match job.await {
        Ok(Ok(())) => Ok(saved),
        Ok(Err(e)) => {
            // `e` names no folder (see `skill_folder_sync`).
            crate::applog::warn(format!("updating a skill folder's commands failed: {e}"));
            Err(FILES_FAILED.to_string())
        }
        Err(_) => {
            crate::applog::warn("updating a skill folder's commands stopped early".to_string());
            Err(FILES_FAILED.to_string())
        }
    }
}
