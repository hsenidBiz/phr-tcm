//! Keeping each skill folder's skill commands in line with the list: written
//! where a folder is switched on and TCM's tools are registered there, taken
//! away where it is switched off, removed, or has no registered tools. A folder is never created here; one gone from disk is left alone.

use std::path::Path;

use super::command_files::{remove_skill_commands_in, write_skill_commands_with};
use crate::skill_folders::{same_path, SkillFolder};
use crate::slash_commands::project_command_dir;

fn is_on(list: &[SkillFolder], path: &str) -> bool {
    list.iter().any(|e| e.enabled && same_path(&e.path, path))
}

/// Registers TCM's tools in a folder: Ok(true) registered, Ok(false) not
/// possible (Claude Code is missing).
pub type Register<'a> = &'a dyn Fn(&str) -> Result<bool, String>;

/// Register the tools in `path` first; the skill commands are written only
/// where that worked (and the bridge's tools are known), and taken away
/// where it did not: a command without its tools is worse than none.
fn settle(path: &str, effective: Option<&[String]>, register: Register) -> Result<(), String> {
    let dir = project_command_dir(path);
    match register(path) {
        Ok(true) => match effective {
            // The error names no folder: it is logged as it stands.
            Some(eff) => write_skill_commands_with(&dir, eff),
            None => Ok(()),
        },
        Ok(false) => remove_skill_commands_in(&dir),
        Err(_) => {
            // The CLI's own text can echo the folder, so only the kind of failure is kept.
            let _ = remove_skill_commands_in(&dir);
            Err("registering TCM's tools in a skill folder failed".to_string())
        }
    }
}

/// Bring the folders in line with a change of the list. First every folder
/// that was on and is not any more loses its skill commands; then every folder
/// newly on is registered (`register`) and, when that worked and the bridge's
/// disabled tools are known (`effective`), given its commands. A folder that
/// is not a directory any more is skipped. Every folder is tried; the first
/// error is returned.
pub fn apply_change(
    before: &[SkillFolder],
    after: &[SkillFolder],
    effective: Option<&[String]>,
    register: Register,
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
        if Path::new(&e.path).is_dir() {
            note(settle(&e.path, effective, register));
        }
    }
    first.map_or(Ok(()), Err)
}

/// Every switched-on folder whose root is still a directory is registered and,
/// where that worked, gets the skill commands; where it did not, TCM's own
/// skill commands there are taken away. The first error is returned.
pub fn sync_all(list: &[SkillFolder], effective: &[String], register: Register) -> Result<(), String> {
    let mut first: Option<String> = None;
    for e in list.iter().filter(|e| e.enabled && Path::new(&e.path).is_dir()) {
        if let Err(err) = settle(&e.path, Some(effective), register) {
            first.get_or_insert(err);
        }
    }
    first.map_or(Ok(()), Err)
}

/// The skill folders' part of a sync. With the Experimental tools offered it
/// is `sync_all`. Otherwise (Experimental off, or Basic mode on) the tools are
/// not offered, so nothing is registered and no folder is made: TCM's skill
/// commands are only taken away from every listed folder.
pub fn sync_skill_folders(list: &[SkillFolder], effective: &[String], register: Register, offered: bool) -> Result<(), String> {
    if offered {
        return sync_all(list, effective, register);
    }
    for e in list.iter().filter(|e| Path::new(&e.path).is_dir()) {
        let _ = remove_skill_commands_in(&project_command_dir(&e.path));
    }
    Ok(())
}
