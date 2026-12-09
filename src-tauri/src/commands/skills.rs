//! Skills commands for the Settings Skills card. Every one refuses while
//! Experimental features are off. Logic is in `crate::skills`.

use std::path::PathBuf;

use crate::cache::{self, keys};
use crate::skills::listing::{available_rows, installed_rows, SkillRow};
use crate::skills::local::{self, LocalAddAnswer};
use crate::skills::source::{list_available, GithubFoundry, Listing};
use crate::skills::{self, install};

/// The skills phr-foundry offers: the session copy while it is fresh, else
/// read again (and kept).
async fn listing(refresh: bool) -> Result<Listing, String> {
    if !refresh {
        if let Some(hit) = cache::session_fresh::<Listing>(&keys::skills_listing(), keys::SKILLS_LISTING_TTL) {
            return Ok(hit);
        }
    }
    let fresh = list_available(&GithubFoundry::live()).await?;
    cache::session_put(&keys::skills_listing(), fresh.clone());
    Ok(fresh)
}

/// File work off the main thread: a skill folder on a disconnected drive
/// must not freeze the window.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| {
        crate::applog::warn(format!("skills: the file work did not finish: {e}"));
        install::SAVE_FAILED.to_string()
    })
}

#[tauri::command]
#[specta::specta]
pub async fn skills_list_installed(app: tauri::AppHandle) -> Result<Vec<SkillRow>, String> {
    crate::experimental::require()?;
    blocking(move || installed_rows(&skills::list_installed(&app))).await
}

#[tauri::command]
#[specta::specta]
pub async fn skills_list_available(app: tauri::AppHandle, refresh: bool) -> Result<Vec<SkillRow>, String> {
    crate::experimental::require()?;
    let listing = listing(refresh).await?;
    blocking(move || available_rows(&skills::list_installed(&app), &listing)).await
}

async fn fetch_and_install(app: &tauri::AppHandle, kit: &str, name: &str) -> Result<Vec<SkillRow>, String> {
    let root = skills::try_root(app).ok_or_else(|| install::SAVE_FAILED.to_string())?;
    let listing = listing(true).await?;
    install::install(&root, &GithubFoundry::live(), &listing, kit, name).await?;
    let app = app.clone();
    blocking(move || installed_rows(&skills::list_installed(&app))).await
}

#[tauri::command]
#[specta::specta]
pub async fn skills_install(app: tauri::AppHandle, kit: String, name: String) -> Result<Vec<SkillRow>, String> {
    crate::experimental::require()?;
    fetch_and_install(&app, &kit, &name).await
}

#[tauri::command]
#[specta::specta]
pub async fn skills_update(app: tauri::AppHandle, kit: String, name: String) -> Result<Vec<SkillRow>, String> {
    crate::experimental::require()?;
    fetch_and_install(&app, &kit, &name).await
}

#[tauri::command]
#[specta::specta]
pub async fn skills_remove(app: tauri::AppHandle, name: String) -> Result<Vec<SkillRow>, String> {
    crate::experimental::require()?;
    let root = skills::try_root(&app).ok_or_else(|| install::SAVE_FAILED.to_string())?;
    blocking(move || {
        install::remove(&root, &name)?;
        Ok(installed_rows(&skills::list_installed(&app)))
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn skills_add_local(app: tauri::AppHandle, path: String) -> Result<LocalAddAnswer, String> {
    crate::experimental::require()?;
    let path = path.trim().to_string();
    if path.is_empty() {
        return Err(local::NOT_A_FOLDER.to_string());
    }
    let root = skills::try_root(&app).ok_or_else(|| install::SAVE_FAILED.to_string())?;
    tokio::task::spawn_blocking(move || local::add_local(&root, &PathBuf::from(path)))
        .await
        .map_err(|e| {
            crate::applog::warn(format!("skills: the folder read did not finish: {e}"));
            install::SAVE_FAILED.to_string()
        })?
}
