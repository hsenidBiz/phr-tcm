//! `index.json` in the skills folder: the record of what is installed.
//! A damaged or hand-edited entry drops out alone and never fails a screen;
//! a file that cannot be read at all is never overwritten.

use std::path::{Component, Path};

use super::{InstalledSkill, SkillSource, LOCAL_KIT};

pub const INDEX_FILE: &str = "index.json";

const READ_ERROR: &str =
    "TCM couldn't read its list of installed skills. Check Settings → Logs, then try again.";
const WRITE_ERROR: &str =
    "TCM could not save the skills list. Check the folder is writable, then try again.";

fn inside(root: &Path, s: &InstalledSkill) -> bool {
    let expected = root.join(&s.kit).join(&s.name);
    s.dir.starts_with(&expected) && !s.dir.components().any(|c| matches!(c, Component::ParentDir))
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Every usable entry, or Err when the file exists but cannot be read or its
/// top level is not a list (so a caller about to rewrite it can refuse). A
/// missing file is an empty list. Entries that do not parse, have an unsafe
/// kit or name, are local with another kit, or are Foundry entries whose
/// folder is not under `root/kit/name` are dropped one by one, each logged.
pub(crate) fn read_strict(root: &Path) -> Result<Vec<InstalledSkill>, String> {
    if !root.is_absolute() {
        crate::applog::warn("the skills folder is not an absolute path");
        return Err(READ_ERROR.to_string());
    }
    let text = match std::fs::read_to_string(root.join(INDEX_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            crate::applog::warn(format!("could not read the skills index: {e}"));
            return Err(READ_ERROR.to_string());
        }
    };
    let values: Vec<serde_json::Value> = serde_json::from_str(&text).map_err(|e| {
        crate::applog::warn(format!("the skills index is not a list: {e}"));
        READ_ERROR.to_string()
    })?;
    let mut out = Vec::new();
    for v in values {
        let s: InstalledSkill = match serde_json::from_value(v) {
            Ok(s) => s,
            Err(e) => {
                crate::applog::warn(format!("dropped a skills index entry that does not parse: {e}"));
                continue;
            }
        };
        let ok = crate::fs_safe::plain_folder_name(&s.kit)
            && crate::fs_safe::plain_folder_name(&s.name)
            && match s.source {
                SkillSource::Foundry => inside(root, &s),
                SkillSource::LocalFolder => s.kit == LOCAL_KIT,
            };
        if ok {
            out.push(s);
        } else {
            crate::applog::warn(format!("dropped a skills index entry that is not valid: {}", s.name));
        }
    }
    Ok(out)
}

/// Every usable entry; anything unreadable is an empty list (logged).
pub fn read(root: &Path) -> Vec<InstalledSkill> {
    read_strict(root).unwrap_or_default()
}

pub fn write(root: &Path, skills: &[InstalledSkill]) -> Result<(), String> {
    if !root.is_absolute() {
        crate::applog::warn("the skills folder is not an absolute path");
        return Err(WRITE_ERROR.to_string());
    }
    std::fs::create_dir_all(root).map_err(|e| {
        crate::applog::warn(format!("could not create the skills folder: {e}"));
        WRITE_ERROR.to_string()
    })?;
    let body = serde_json::to_string_pretty(skills).map_err(|e| {
        crate::applog::warn(format!("could not serialise the skills index: {e}"));
        WRITE_ERROR.to_string()
    })?;
    crate::ai_tools::atomic_write(&root.join(INDEX_FILE), &body).map_err(|e| {
        crate::applog::warn(format!("could not write the skills index: {e}"));
        WRITE_ERROR.to_string()
    })
}

/// Records `skill`, replacing any entry with the same name. Refuses when the
/// existing file cannot be read, rather than overwrite it.
pub fn upsert(root: &Path, skill: InstalledSkill) -> Result<(), String> {
    let mut all = read_strict(root)?;
    all.retain(|s| !same(&s.name, &skill.name));
    all.push(skill);
    write(root, &all)
}

pub fn forget(root: &Path, name: &str) -> Result<(), String> {
    let mut all = read_strict(root)?;
    all.retain(|s| !same(&s.name, name));
    write(root, &all)
}

/// Whether `name` is already recorded from a different source (names are
/// unique across the library, and Windows folder names ignore case).
pub fn name_taken_by_other_source(root: &Path, name: &str, source: SkillSource) -> bool {
    read(root).iter().any(|s| same(&s.name, name) && s.source != source)
}
