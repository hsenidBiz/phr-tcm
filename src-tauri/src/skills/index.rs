//! `index.json` in the skills folder: the record of what is installed.
//! A damaged or hand-edited file never fails a screen - bad entries drop out.

use std::path::{Component, Path};

use super::{InstalledSkill, SkillSource};

pub const INDEX_FILE: &str = "index.json";

fn inside(root: &Path, dir: &Path) -> bool {
    dir.starts_with(root) && !dir.components().any(|c| matches!(c, Component::ParentDir))
}

/// Every usable entry. A missing or corrupt file is an empty list. Entries
/// with an unsafe kit or name are dropped, and so are Foundry entries whose
/// folder is not inside `root` (removal must never be pointed elsewhere). A
/// local folder entry may live anywhere: it is the person's own folder.
pub fn read(root: &Path) -> Vec<InstalledSkill> {
    let Ok(text) = std::fs::read_to_string(root.join(INDEX_FILE)) else {
        return Vec::new();
    };
    let Ok(all) = serde_json::from_str::<Vec<InstalledSkill>>(&text) else {
        return Vec::new();
    };
    all.into_iter()
        .filter(|s| crate::fs_safe::plain_folder_name(&s.kit) && crate::fs_safe::plain_folder_name(&s.name))
        .filter(|s| s.source != SkillSource::Foundry || inside(root, &s.dir))
        .collect()
}

pub fn write(root: &Path, skills: &[InstalledSkill]) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| {
        crate::applog::warn(format!("could not create the skills folder: {e}"));
        "TCM could not save the skills list. Check the folder is writable, then try again.".to_string()
    })?;
    let body = serde_json::to_string_pretty(skills).map_err(|e| e.to_string())?;
    crate::ai_tools::atomic_write(&root.join(INDEX_FILE), &body).map_err(|e| {
        crate::applog::warn(format!("could not write the skills index: {e}"));
        "TCM could not save the skills list. Check the folder is writable, then try again.".to_string()
    })
}

/// Records `skill`, replacing any entry with the same name.
pub fn upsert(root: &Path, skill: InstalledSkill) -> Result<(), String> {
    let mut all = read(root);
    all.retain(|s| s.name != skill.name);
    all.push(skill);
    write(root, &all)
}

pub fn forget(root: &Path, name: &str) -> Result<(), String> {
    let mut all = read(root);
    all.retain(|s| s.name != name);
    write(root, &all)
}

/// Whether `name` is already recorded from a different source (names are
/// unique across the library).
pub fn name_taken_by_other_source(root: &Path, name: &str, source: SkillSource) -> bool {
    read(root).iter().any(|s| s.name == name && s.source != source)
}
