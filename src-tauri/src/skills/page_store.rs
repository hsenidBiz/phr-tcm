//! Preview pages on disk, one `<id>.json` each under the pages folder. One
//! job: keep, list, read and remove them, and say so to the listeners. What
//! a page may contain is `page_spec`'s job; a stored spec is re-validated by
//! whoever reads it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::events::page_changed;
use super::page_spec::{is_slug, PageSpec};

pub const MAX_PAGES: usize = 50;
pub const PAGES_FULL: &str = "There are already 50 preview pages - remove one with remove_skill_page, or ask the person to remove one in Skill previews.";

const SAVE_FAILED: &str = "the preview page could not be saved - Settings → Logs has the details";
const REMOVE_FAILED: &str = "the preview page could not be removed - Settings → Logs has the details";
const READ_FAILED: &str = "the preview page could not be read - Settings → Logs has the details";
const STORED_SCHEMA: u32 = 1;

/// Held across the exists / count / write of `save` and the delete of `remove`, so two definers cannot both pass the cap.
static WRITE: Mutex<()> = Mutex::new(());

/// What is kept on disk: the spec as sent (re-validated on every read) and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPage {
    pub schema: u32,
    /// RFC 3339.
    pub defined_at: String,
    pub spec: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    New,
    Replaced,
}

/// `<local_data>/skill-pages` (what `lib.rs` passes to `runtime::set_pages_root`).
pub fn pages_dir(local_data: &Path) -> PathBuf {
    local_data.join("skill-pages")
}

fn not_a_page(id: &str) -> String {
    format!("\"{id}\" is not a preview page")
}

fn file_of(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn ids(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    ids.sort();
    ids
}

/// Writes `<id>.json` atomically; refuses a NEW id past `MAX_PAGES`; then
/// tells the listeners. `spec_json` is the validated spec's original value.
pub fn save(dir: &Path, page: &PageSpec, spec_json: &Value, now: &str) -> Result<Saved, String> {
    if !is_slug(&page.id) {
        return Err(not_a_page(&page.id));
    }
    let path = file_of(dir, &page.id);
    let stored = StoredPage { schema: STORED_SCHEMA, defined_at: now.to_string(), spec: spec_json.clone() };
    let text = serde_json::to_string_pretty(&stored).map_err(|e| failed(&format!("encode {}: {e}", page.id), SAVE_FAILED))?;
    let existed = {
        let _lock = WRITE.lock().unwrap_or_else(|p| p.into_inner());
        let existed = path.is_file();
        if !existed && ids(dir).len() >= MAX_PAGES {
            return Err(PAGES_FULL.to_string());
        }
        std::fs::create_dir_all(dir).map_err(|e| failed(&format!("create the pages folder: {e}"), SAVE_FAILED))?;
        crate::ai_tools::atomic_write(&path, &text).map_err(|e| failed(&format!("write {}: {e}", page.id), SAVE_FAILED))?;
        existed
    };
    page_changed(&page.id);
    Ok(if existed { Saved::Replaced } else { Saved::New })
}

fn failed(raw: &str, sentence: &str) -> String {
    crate::applog::warn(format!("preview page: {raw}"));
    sentence.to_string()
}

/// Every `<id>.json`, sorted by id; an unreadable file is logged and listed
/// with its sentence.
pub fn list(dir: &Path) -> Vec<(String, Result<StoredPage, String>)> {
    ids(dir).into_iter().map(|id| {
        let page = read_file(dir, &id);
        (id, page)
    }).collect()
}

pub fn read(dir: &Path, id: &str) -> Result<StoredPage, String> {
    if !is_slug(id) || !file_of(dir, id).is_file() {
        return Err(not_a_page(id));
    }
    read_file(dir, id)
}

fn read_file(dir: &Path, id: &str) -> Result<StoredPage, String> {
    let text = std::fs::read_to_string(file_of(dir, id)).map_err(|e| failed(&format!("read {id}: {e}"), READ_FAILED))?;
    serde_json::from_str(&text).map_err(|e| failed(&format!("parse {id}: {e}"), READ_FAILED))
}

/// Removes `<id>.json` (an id that is not a slug, or not there, is `Err`);
/// then tells the listeners.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let path = file_of(dir, id);
    if !is_slug(id) || !path.is_file() {
        return Err(not_a_page(id));
    }
    {
        let _lock = WRITE.lock().unwrap_or_else(|p| p.into_inner());
        std::fs::remove_file(&path).map_err(|e| failed(&format!("remove {id}: {e}"), REMOVE_FAILED))?;
    }
    page_changed(id);
    Ok(())
}
