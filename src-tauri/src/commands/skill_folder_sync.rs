//! Keeping each skill folder's skill commands in line with the list: written
//! where a folder is switched on, taken away where it is switched off or
//! removed. A folder is never created here; one gone from disk is left alone.

use std::path::Path;

use super::command_files::{remove_skill_commands_in, write_skill_commands_with};
use crate::skill_folders::{same_path, SkillFolder};
use crate::slash_commands::project_command_dir;

fn is_on(list: &[SkillFolder], path: &str) -> bool {
    list.iter().any(|e| e.enabled && same_path(&e.path, path))
}

/// Bring the folders in line with a change of the list. First every folder
/// that was on and is not any more loses its skill commands; then every folder
/// newly on is registered (`register`) and, only when the bridge's disabled
/// tools are known (`effective`), given its commands. A folder that is not a
/// directory any more is skipped. Every folder is tried; the first error is
/// returned.
pub fn apply_change(
    before: &[SkillFolder],
    after: &[SkillFolder],
    effective: Option<&[String]>,
    register: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut first: Option<String> = None;
    let mut note = |r: Result<(), String>| {
        if let Err(e) = r {
            first.get_or_insert(e);
        }
    };
    for e in before.iter().filter(|e| e.enabled && !is_on(after, &e.path)) {
        if Path::new(&e.path).is_dir() {
            note(remove_skill_commands_in(&project_command_dir(&e.path)));
        }
    }
    for e in after.iter().filter(|e| e.enabled && !is_on(before, &e.path)) {
        if !Path::new(&e.path).is_dir() {
            continue;
        }
        match register(&e.path) {
            Ok(()) => {
                if let Some(eff) = effective {
                    note(write_skill_commands_with(&project_command_dir(&e.path), eff));
                }
            }
            Err(err) => note(Err(err)),
        }
    }
    first.map_or(Ok(()), Err)
}

/// Write the skill commands into every switched-on folder whose root is still a
/// directory. The first error is returned.
pub fn sync_all(list: &[SkillFolder], effective: &[String]) -> Result<(), String> {
    let mut first: Option<String> = None;
    for e in list.iter().filter(|e| e.enabled && Path::new(&e.path).is_dir()) {
        if let Err(err) = write_skill_commands_with(&project_command_dir(&e.path), effective) {
            first.get_or_insert(err);
        }
    }
    first.map_or(Ok(()), Err)
}
