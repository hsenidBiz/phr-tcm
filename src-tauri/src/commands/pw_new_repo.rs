//! Choosing between the two Playwright repos, and the new repo's
//! environments.

use crate::app_settings::AppSettings;
use crate::pw_repo::kind::{self, RepoKind};
use crate::pw_repo::new_repo::environments::{self, RepoEnvironment};
use crate::pw_repo::runner::NOT_THE_CHOSEN_CLONE;

/// Saves a picked folder as the repo it is, and shows that repo. Nothing is
/// saved for a folder that is neither.
#[tauri::command]
#[specta::specta]
pub async fn choose_playwright_folder(app: tauri::AppHandle, path: String) -> Result<AppSettings, String> {
    let (kind, path) = kind::chosen_folder(&path)?;
    // Only the current repo's rules go into the agent files.
    let resync = kind == RepoKind::Current;
    super::app_settings::save_playwright(app, resync, move |s| kind::keep_folder(s, &path, kind)).await
}

/// Which repo the Playwright tab shows.
#[tauri::command]
#[specta::specta]
pub async fn set_playwright_shown(app: tauri::AppHandle, kind: RepoKind) -> Result<AppSettings, String> {
    super::app_settings::save_playwright(app, false, move |s| s.playwright_shown = kind).await
}

/// The environment the new repo's commands run in; empty for none. Refused
/// unless a command could run in it.
#[tauri::command]
#[specta::specta]
pub async fn set_playwright_new_env(app: tauri::AppHandle, env: String) -> Result<AppSettings, String> {
    if !env.is_empty() {
        let clone = crate::app_settings::current().playwright_new_clone;
        environments::ready(std::path::Path::new(&clone), &env)?;
    }
    super::app_settings::save_playwright(app, false, move |s| s.playwright_new_env = env).await
}

/// The environments of the new repo at `clone`, which must be the saved one.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_new_environments(clone: String) -> Result<Vec<RepoEnvironment>, String> {
    let _t = crate::pw_repo::timed("pw_new_environments");
    match super::pw_repo::chosen(&clone)? {
        (root, RepoKind::New) => Ok(environments::list(&root)),
        _ => Err(NOT_THE_CHOSEN_CLONE.to_string()),
    }
}
