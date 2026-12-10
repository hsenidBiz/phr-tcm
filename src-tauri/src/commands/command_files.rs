//! Writing the slash command and agent files: `sync_commands` brings the
//! command folder into line with which tools are on, `write_commands_in` and
//! `write_agents_in` do the writes, and the `remove_*` functions take them away
//! with a registration. `commands::ai_tools` re-exports the public ones.

use std::path::PathBuf;

use super::ai_tools::{home_dir, not_in_dev, root_of};
use crate::ai_tools::{atomic_write};
use crate::autorun::pw_rules::without_read_dates;
use crate::slash_commands::{
    agent_dir, command_dir, command_files_in, skill_command_files_in, SKILL_COMMANDS, legacy_command_path, project_agent_dir,
    project_command_dir, remove_legacy_command, AGENT_PREFIX, COMMAND_MARKER,
};

/// Bring a command directory into line with which tools are on: the
/// repository's when one is set, else the global one. A no-op unless the
/// directory already exists - somebody who never registered should not
/// acquire a command set because they changed an unrelated setting.
///
/// Public so `set_bridge_context` can call it when the AI Bridge tab's
/// toggles move.
pub fn sync_commands(disabled: &[String], working_dir: Option<&str>) {
    if not_in_dev().is_err() {
        return;
    }
    sweep_old_global_skill_commands(&home_dir());
    if let Err(e) = super::skill_folder_sync::sync_skill_folders(
        &crate::skill_folders::current(),
        &crate::ai_tools::effective_disabled(disabled),
        &super::ai_tools::register_tools_in_skill_folder,
        crate::experimental::tools_offered(),
    ) {
        // `e` names no folder: the skill-folder sync reports the kind of failure only.
        crate::applog::warn(format!("could not sync the skill folders: {e}"));
    }
    let (dir, _) = sync_folders(working_dir);
    if !dir.is_dir() {
        return;
    }
    if let Err(e) = write_commands_in(&dir, disabled) {
        crate::applog::warn(format!("could not sync the Claude Code commands: {e}"));
    }
    sync_agents(disabled, working_dir);
}

/// An earlier version wrote the skill commands into the machine-wide command
/// folder. They only work in a skill folder now, so TCM's own copies go from
/// there on every sync, whatever the working repository is. Files only: the
/// folder stays (its being there says TCM is registered machine-wide), and a
/// file without TCM's marker is never touched. The home folder can never be a
/// skill folder, so nothing wanted is lost.
pub fn sweep_old_global_skill_commands(home: &str) {
    remove_skill_command_files(&command_dir(home));
}

/// The command folder and the agents folder beside it that a sync picks:
/// the repository's when one is set, else the global ones.
pub(crate) fn sync_folders(working_dir: Option<&str>) -> (PathBuf, PathBuf) {
    match root_of(working_dir) {
        Some(r) => (project_command_dir(r), project_agent_dir(r)),
        None => (command_dir(&home_dir()), agent_dir(&home_dir())),
    }
}

/// The clone set on the Playwright tab, as the app has it now.
pub(crate) fn clone_now() -> String {
    crate::app_settings::current().playwright_clone
}

/// Bring the agents folder beside the command folder `sync_commands` picks
/// into line with the rules as they are now (the Playwright repo's files are
/// read afresh): only a file whose content changed is rewritten. A no-op
/// unless that command folder exists, as `sync_commands` is. A failure is
/// logged, never returned.
pub fn sync_agents(disabled: &[String], working_dir: Option<&str>) {
    if not_in_dev().is_err() {
        return;
    }
    let (dir, agents) = sync_folders(working_dir);
    if !dir.is_dir() {
        return;
    }
    if let Err(e) = write_agents_in(&agents, disabled, &clone_now()) {
        crate::applog::warn(format!("could not sync the Claude Code agents: {e}"));
    }
}

/// An agent file of ours: named `tcm-*.md` and carrying `COMMAND_MARKER`.
/// The agents folder is shared with the person's own agents, so nothing
/// else in it is ever overwritten or removed.
fn is_our_agent_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(AGENT_PREFIX))
        && matches!(std::fs::read_to_string(path), Ok(t) if t.contains(COMMAND_MARKER))
}

/// Write the role files into `dir` (see `agent_files_in`), sweeping an old
/// one of ours that is no longer wanted. Same refusals as `write_commands_in`
/// for a wanted path holding somebody else's file. A wanted file whose
/// content already equals what is on disk is not written. Ok: the paths
/// written.
pub fn write_agents_in(dir: &std::path::Path, disabled: &[String], clone: &str) -> Result<Vec<PathBuf>, String> {
    write_agents_on(dir, disabled, clone, &chrono::Local::now().format("%Y-%m-%d").to_string())
}

/// `write_agents_in` on `date` (`YYYY-MM-DD`). A file that differs from the
/// wanted one only in the day it says it read the repo is already what it
/// should be, so the date moves only when the rules do.
pub fn write_agents_on(dir: &std::path::Path, disabled: &[String], clone: &str, date: &str) -> Result<Vec<PathBuf>, String> {
    let wanted = crate::ai_tools::agent_files_on(dir, &crate::ai_tools::effective_disabled(disabled), clone, date);

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let keep = wanted.iter().any(|(p, _)| *p == path);
            if !keep && is_our_agent_file(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    if wanted.is_empty() {
        // Nothing to write: do not create the folder just to leave it empty.
        return Ok(Vec::new());
    }

    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    let mut first_error: Option<String> = None;
    let mut written: Vec<PathBuf> = Vec::new();
    for (path, contents) in wanted {
        match std::fs::read_to_string(&path) {
            Ok(t) if !t.contains(COMMAND_MARKER) => {
                let msg = format!(
                    "{} already exists and was not written by this app - left alone",
                    path.display()
                );
                first_error.get_or_insert(msg);
                continue;
            }
            // Ours, and already what it should be.
            Ok(t) if t == contents || without_read_dates(&t) == without_read_dates(&contents) => continue,
            _ => {}
        }
        match atomic_write(&path, &contents) {
            Ok(()) => written.push(path),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(written),
    }
}

/// Take the role files away with the registration. Ours only; the folder
/// goes only if that leaves it empty.
pub fn remove_agents_in(dir: &std::path::Path) -> Result<(), String> {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_our_agent_file(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Write the command set into `dir`, dropping ours for any tool that is
/// switched off. Refuses to overwrite a file this app did not write - the
/// paths are predictable and shared with whatever else the user keeps
/// there. One failure does not abandon the rest, but the first reason is
/// reported.
pub fn write_commands_in(dir: &std::path::Path, disabled: &[String]) -> Result<(), String> {
    write_commands_with(dir, &crate::ai_tools::effective_disabled(disabled))
}

/// `write_commands_in` for a disabled set already made effective
/// (`ai_tools::effective_disabled_under`), so a caller - a test - can say
/// whether app Basic mode is on without touching the process-wide setting.
pub fn write_commands_with(dir: &std::path::Path, effective: &[String]) -> Result<(), String> {
    write_commands_for(dir, effective, crate::skill_folders::command_dir_is_on(&crate::skill_folders::current(), dir))
}

/// A marker-stamped file of ours named for one of the skill commands.
fn is_our_skill_command(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
        && path.file_stem().and_then(|n| n.to_str()).is_some_and(|n| SKILL_COMMANDS.contains(&n))
        && matches!(std::fs::read_to_string(path), Ok(t) if t.contains(COMMAND_MARKER))
}

/// Write the ordinary command set into `dir`. The sweep takes a
/// marker-stamped skill command unless `keep_skill` (the folder is a skill
/// folder, whose copies `write_skill_commands_with` keeps).
pub fn write_commands_for(dir: &std::path::Path, effective: &[String], keep_skill: bool) -> Result<(), String> {
    // An earlier version wrote one top-level GLOBAL file. Leaving it would
    // put `/tcm-testcases` in the picker beside the namespaced set. Only
    // ours, and only when writing the global set.
    if dir == command_dir(&home_dir()) {
        remove_legacy_command(&home_dir());
    }

    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;

    // A tool switched off loses its command; switched back on, it returns.
    let wanted = command_files_in(dir, effective);

    // Sweep the directory itself, not just the paths `COMMANDS` names
    // today: a command that was renamed or dropped from that const (this
    // branch trimmed 17 down to 7) still has its old `.md` file sitting in
    // every existing install, and a loop bounded by the current `COMMANDS`
    // can never see - let alone remove - a file no longer named by it.
    // Ours only: a file without the marker is somebody else's and is never
    // touched.
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let keep = wanted.iter().any(|(p, _)| *p == path) || (keep_skill && is_our_skill_command(&path));
            if !keep && matches!(std::fs::read_to_string(&path), Ok(t) if t.contains(COMMAND_MARKER)) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    let mut first_error: Option<String> = None;
    for (path, contents) in wanted {
        if matches!(std::fs::read_to_string(&path), Ok(t) if !t.contains(COMMAND_MARKER)) {
            let msg = format!(
                "{} already exists and was not written by this app - left alone",
                path.display()
            );
            first_error.get_or_insert(msg);
            continue;
        }
        if let Err(e) = atomic_write(&path, &contents) {
            first_error.get_or_insert(e);
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Write a skill folder's skill commands into `dir`, and nothing else. A
/// marker-stamped skill file that is no longer wanted goes; a file without
/// the marker is never overwritten or removed.
pub fn write_skill_commands_with(dir: &std::path::Path, effective: &[String]) -> Result<(), String> {
    let wanted = skill_command_files_in(dir, effective);
    remove_skill_command_files_except(dir, &wanted);
    if wanted.is_empty() {
        // Nothing to write: do not create the folder just to leave it empty.
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create the skill command folder ({:?})", e.kind()))?;
    let mut first_error: Option<String> = None;
    for (path, contents) in wanted {
        if matches!(std::fs::read_to_string(&path), Ok(t) if !t.contains(COMMAND_MARKER)) {
            first_error.get_or_insert("a skill command file already exists and was not written by this app - left alone".to_string());
            continue;
        }
        if atomic_write(&path, &contents).is_err() {
            first_error.get_or_insert("a skill command file could not be written".to_string());
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Remove TCM's marker-stamped skill command files from `dir` that are not
/// in `wanted`. Files only.
fn remove_skill_command_files_except(dir: &std::path::Path, wanted: &[(PathBuf, String)]) {
    for stem in SKILL_COMMANDS {
        let path = dir.join(format!("{stem}.md"));
        if !wanted.iter().any(|(p, _)| *p == path) && is_our_skill_command(&path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Remove every marker-stamped skill command file of ours from `dir`. Files
/// only, never the folder.
pub fn remove_skill_command_files(dir: &std::path::Path) {
    remove_skill_command_files_except(dir, &[]);
}

/// Take a skill folder's skill commands away: ours only, then the folder if
/// that leaves it empty.
pub fn remove_skill_commands_in(dir: &std::path::Path) -> Result<(), String> {
    remove_skill_command_files(dir);
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Take a command set away with its registration - a command pointing at
/// tools that are no longer connected is worse than none. Ours only.
pub(crate) fn remove_commands_in(dir: &std::path::Path) -> Result<(), String> {
    remove_commands_for(dir, crate::skill_folders::command_dir_is_on(&crate::skill_folders::current(), dir))
}

/// `remove_commands_in` with `keep_skill` said: a marker-stamped skill
/// command goes too, unless `keep_skill`.
pub fn remove_commands_for(dir: &std::path::Path, keep_skill: bool) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = command_files_in(dir, &[]).into_iter().map(|(p, _)| p).collect();
    if !keep_skill {
        paths.extend(SKILL_COMMANDS.iter().map(|s| dir.join(format!("{s}.md"))));
    }
    if dir == command_dir(&home_dir()) {
        paths.push(legacy_command_path(&home_dir()));
    }
    for path in paths {
        if matches!(std::fs::read_to_string(&path), Ok(t) if t.contains(COMMAND_MARKER)) {
            let _ = std::fs::remove_file(&path);
        }
    }
    // Only if empty - `remove_dir` refuses otherwise, which is exactly the
    // guard wanted when the user has put something of their own in there.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}
