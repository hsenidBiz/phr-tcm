//! The folders the test case generation skill is set up for, kept in the app
//! settings, and the path rules that decide whether a folder is covered.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SkillFolder {
    pub path: String,
    pub enabled: bool,
}

pub enum FolderChange {
    Add(String),
    Remove(String),
    SetEnabled(String, bool),
}

pub const NOT_A_SKILL_FOLDER: &str = "The test case generation skill is set up for chosen folders only. Add this folder in Settings → Skills → Skill folders.";
pub const NOT_FOUND: &str = "That folder could not be found. Pick it again.";
pub const TOO_WIDE: &str = "Pick a project folder. Your home folder or a whole drive would make the skill available almost everywhere.";

/// One spelling for every comparison: separators, the long-path prefix, trailing
/// separators and case do not matter.
fn norm(p: &str) -> String {
    let s = p.trim().replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.trim_end_matches('\\').to_lowercase()
}

pub fn same_path(a: &str, b: &str) -> bool {
    norm(a) == norm(b)
}

/// `folder` is `root` itself or somewhere below it, never a sibling that
/// merely shares a prefix.
pub fn is_within(folder: &str, root: &str) -> bool {
    let (f, r) = (norm(folder), norm(root));
    f == r || f.starts_with(&format!("{r}\\"))
}

/// Some switched-on entry holds `folder`.
pub fn covers(list: &[SkillFolder], folder: &str) -> bool {
    list.iter().any(|e| e.enabled && is_within(folder, &e.path))
}

pub fn current() -> Vec<SkillFolder> {
    crate::app_settings::current().skill_folders
}

/// Whether the skill is set up for `folder`; never for no folder.
pub fn here(folder: Option<&str>) -> bool {
    folder.is_some_and(|f| covers(&current(), f))
}

/// `list` after `change`. An unknown folder to remove or switch changes
/// nothing. Adding refuses a folder that is not an existing absolute
/// directory, and the home folder or a drive root.
pub fn changed(list: &[SkillFolder], change: &FolderChange, home: &str) -> Result<Vec<SkillFolder>, String> {
    let mut out = list.to_vec();
    match change {
        FolderChange::Add(path) => {
            let path = path.trim();
            let p = Path::new(path);
            // A part that is `.` or `..`, or ends in a dot or a space (Windows
            // strips those), can name the home folder or a drive root in a
            // spelling the comparison below does not know; ask for the plain path.
            if path.split(['/', '\\']).any(|part| part.ends_with(['.', ' '])) {
                return Err(NOT_FOUND.to_string());
            }
            if !p.is_absolute() || !p.is_dir() {
                return Err(NOT_FOUND.to_string());
            }
            if same_path(path, home) || p.parent().is_none() || norm(path).len() <= 2 {
                return Err(TOO_WIDE.to_string());
            }
            match out.iter_mut().find(|e| same_path(&e.path, path)) {
                Some(e) => e.enabled = true,
                None => out.push(SkillFolder { path: path.to_string(), enabled: true }),
            }
        }
        FolderChange::Remove(path) => out.retain(|e| !same_path(&e.path, path)),
        FolderChange::SetEnabled(path, on) => {
            if let Some(e) = out.iter_mut().find(|e| same_path(&e.path, path)) {
                e.enabled = *on;
            }
        }
    }
    Ok(out)
}

/// `dir` is the `/tcm` command folder of a switched-on entry.
pub fn command_dir_is_on(list: &[SkillFolder], dir: &Path) -> bool {
    let dir = dir.to_string_lossy();
    list.iter().any(|e| e.enabled && same_path(&crate::ai_tools::project_command_dir(&e.path).to_string_lossy(), &dir))
}
