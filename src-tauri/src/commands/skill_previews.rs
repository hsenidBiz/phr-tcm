//! The Skill previews screen's own commands over the stored preview pages.
//! Each wraps the same `skills::page_store` / `page_view` functions the AI
//! bridge routes use; every one refuses while Experimental features are off.
//! The `_in` cores take the folders and the switch, so a test touches neither
//! the process-wide roots nor the setting.

use crate::skills::page_store;
use crate::skills::page_view::{self, SkillPageSummary, SkillPageView};
use crate::skills::workspace::common::blocking;
use std::path::Path;

/// The page summaries, one per stored page.
pub fn list_previews_in(pages_dir: &Path, experimental: bool) -> Result<Vec<SkillPageSummary>, String> {
    crate::experimental::require_on(experimental)?;
    Ok(page_view::summaries(page_store::list(pages_dir)))
}

/// One page, drawn: `installed` asks whether the page's skill is in the library.
pub fn read_preview_in(
    pages_dir: &Path,
    work_root: &Path,
    id: &str,
    experimental: bool,
    installed: impl Fn(&str) -> bool,
) -> Result<SkillPageView, String> {
    crate::experimental::require_on(experimental)?;
    let stored = page_store::read(pages_dir, id)?;
    let skill = stored.spec.get("skill").and_then(|s| s.as_str()).unwrap_or_default();
    let is_installed = installed(skill);
    page_view::view(&stored, work_root, is_installed)
}

/// Removes one page (and tells the listeners).
pub fn remove_preview_in(pages_dir: &Path, id: &str, experimental: bool) -> Result<(), String> {
    crate::experimental::require_on(experimental)?;
    page_store::remove(pages_dir, id)
}

fn stopped(failure: (u16, String)) -> String {
    failure.1
}

#[tauri::command]
#[specta::specta]
pub async fn list_skill_previews() -> Result<Vec<SkillPageSummary>, String> {
    crate::experimental::require()?;
    let pages = crate::skills::runtime::pages_root()?;
    blocking(move || list_previews_in(&pages, true)).await.map_err(stopped)?
}

#[tauri::command]
#[specta::specta]
pub async fn read_skill_preview(id: String) -> Result<SkillPageView, String> {
    crate::experimental::require()?;
    let pages = crate::skills::runtime::pages_root()?;
    let work = crate::skills::runtime::work_root()?;
    let library = crate::skills::runtime::library_root()?;
    blocking(move || {
        read_preview_in(&pages, &work, &id, crate::experimental::on(), move |name| crate::skills::installed_in(&library, name).is_some())
    })
    .await
    .map_err(stopped)?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_skill_preview(id: String) -> Result<(), String> {
    crate::experimental::require()?;
    let pages = crate::skills::runtime::pages_root()?;
    blocking(move || remove_preview_in(&pages, &id, true)).await.map_err(stopped)?
}
