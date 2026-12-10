//! Skills in TCM: folders of instructions (`SKILL.md`) an assistant follows.
//! What TCM does in place of a skill's scripts is built into the app
//! (`tcm_map`) and checked against each installed skill (`drift`).
//! Skill files are data; they are never executed or loaded as HTML or script.

pub mod answers;
pub mod ask;
pub mod draw;
pub mod drift;
pub mod events;
pub mod index;
pub mod install;
pub mod listing;
pub mod local;
pub mod page_data;
pub mod page_spec;
pub mod page_store;
pub mod page_view;
pub mod pairwise;
pub mod runtime;
pub mod skill_md;
pub mod skill_text;
pub mod source;
pub mod tcm_map;
pub mod workspace;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::Manager;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum SkillSource {
    Foundry,
    LocalFolder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct InstalledSkill {
    pub kit: String,
    pub name: String,
    pub source: SkillSource,
    pub commit: Option<String>,
    pub dir: PathBuf,
    /// Foundry only: the git tree sha of the skill's folder when installed (update check).
    #[serde(default)]
    pub folder_sha: Option<String>,
}

/// The kit name given to skills from a person's own folder.
pub const LOCAL_KIT: &str = "local";
pub const SKILL_FILE: &str = "SKILL.md";

/// `skills/` under the app's local data dir. None (with the reason logged)
/// when the OS will not say where that is.
pub fn try_root(app: &tauri::AppHandle) -> Option<PathBuf> {
    match app.path().app_local_data_dir() {
        Ok(dir) => Some(dir.join("skills")),
        Err(e) => {
            crate::applog::warn(format!("could not resolve the skills folder: {e}"));
            None
        }
    }
}

pub fn root(app: &tauri::AppHandle) -> PathBuf {
    try_root(app).unwrap_or_default()
}

pub fn installed(app: &tauri::AppHandle, name: &str) -> Option<InstalledSkill> {
    installed_in(&try_root(app)?, name)
}

pub fn list_installed(app: &tauri::AppHandle) -> Vec<InstalledSkill> {
    try_root(app).map(|r| list_installed_in(&r)).unwrap_or_default()
}

pub fn installed_in(root: &Path, name: &str) -> Option<InstalledSkill> {
    index::read(root).into_iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

/// Every installed skill, sorted by kit then name.
pub fn list_installed_in(root: &Path) -> Vec<InstalledSkill> {
    let mut all = index::read(root);
    all.sort_by(|a, b| (&a.kit, &a.name).cmp(&(&b.kit, &b.name)));
    all
}
