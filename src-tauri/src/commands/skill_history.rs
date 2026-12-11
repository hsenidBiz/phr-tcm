//! The Test Case Generator's History commands: the list of live and cleared
//! workspaces, and clearing one into History. Both refuse while Experimental
//! features are off.

use super::skill_workspace::blocking;
use crate::skills::workspace::history::{self, SkillHistoryEntry};
use crate::skills::workspace::SETUP_LOCK;

/// Live workspaces, then cleared copies, newest first.
#[tauri::command]
#[specta::specta]
pub async fn skill_history(organization: String) -> Result<Vec<SkillHistoryEntry>, String> {
    crate::experimental::require()?;
    let work = crate::skills::runtime::work_root()?;
    let hist = crate::skills::runtime::history_root()?;
    blocking(move || history::history_in(&work, &hist, &organization)).await
}

/// Move a feature's workspace into History. Refused while a question waits for it.
#[tauri::command]
#[specta::specta]
pub async fn skill_workspace_clear(
    state: tauri::State<'_, crate::filewatch::FileWatchState>,
    organization: String,
    feature: String,
) -> Result<SkillHistoryEntry, String> {
    crate::experimental::require()?;
    clear_with(&state, organization, feature).await
}

/// The clear itself: refuses while Experimental features are off, a question waits,
/// or cases wait in the queue; releases the feature's file watches; then moves it.
pub async fn clear_with(watch: &crate::filewatch::FileWatchState, organization: String, feature: String) -> Result<SkillHistoryEntry, String> {
    crate::experimental::require()?;
    let work = crate::skills::runtime::work_root()?;
    let hist = crate::skills::runtime::history_root()?;
    let _one_at_a_time = SETUP_LOCK.lock().await;
    if let Some(sentence) = history::ask_blocks(&feature) {
        return Err(sentence.to_string());
    }
    let (w, o, f) = (work.clone(), organization.clone(), feature.clone());
    if let Some(sentence) = blocking(move || history::queue_blocks(&w, &o, &f)).await?? {
        return Err(sentence.to_string());
    }
    // A watch on the feature's upload folder would make Windows refuse the rename.
    if let Ok(live) = crate::skills::workspace::feature_dir_in(&work, &feature) {
        crate::filewatch::stop_inside(watch, &live);
    }
    let name = feature.clone();
    let entry = blocking(move || history::clear_in(&work, &hist, &organization, &name, chrono::Utc::now())).await??;
    crate::skills::events::workspace_changed(&feature);
    Ok(entry)
}
