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
pub async fn skill_workspace_clear(organization: String, feature: String) -> Result<SkillHistoryEntry, String> {
    crate::experimental::require()?;
    let work = crate::skills::runtime::work_root()?;
    let hist = crate::skills::runtime::history_root()?;
    let _one_at_a_time = SETUP_LOCK.lock().await;
    if let Some(sentence) = history::ask_blocks(&feature) {
        return Err(sentence.to_string());
    }
    let name = feature.clone();
    let entry = blocking(move || history::clear_in(&work, &hist, &organization, &name, chrono::Utc::now())).await??;
    crate::skills::events::workspace_changed(&feature);
    Ok(entry)
}
