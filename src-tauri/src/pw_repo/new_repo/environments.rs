//! The new repo's environments: one folder of `profiles/` each, with a
//! settings file (`.env.…`) at the repo's root.
//!
//! **A settings file is never opened**: it holds passwords. Only whether it
//! is there is asked (`is_file`). From `profile.json` only `appVersion` and
//! `data.shared` are taken.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;

/// Whether an environment can be used, and if not why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum EnvState {
    Ready,
    /// No settings file: not set up on this machine.
    NoFile,
    /// More than one settings file, which the repo refuses.
    TwoFiles,
    /// `profile.json` is missing or cannot be read.
    BadProfile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RepoEnvironment {
    pub name: String,
    pub state: EnvState,
    /// The application version of its profile; empty when it names none.
    pub version: String,
    /// Its data is shared with other people.
    pub shared: bool,
}

pub const NONE_CHOSEN: &str = "No environment is chosen. Choose one in the Playwright tab, then try again.";
pub const UNKNOWN: &str = "The repo has no environment of that name. Use Refresh, then choose one.";

/// `^[a-z0-9][a-z0-9_]*$`: what the repo accepts, which leaves `_template` out.
fn is_name(name: &str) -> bool {
    !name.starts_with('_') && !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// How many settings files `name` has, of the three names the repo accepts.
/// Without an underscore the first two are one name.
fn settings_files(root: &Path, name: &str) -> usize {
    let dotted = name.replace('_', ".");
    let mut names = vec![format!(".env.{name}"), format!(".env.{dotted}"), format!(".env.{dotted}.playwright")];
    names.dedup();
    names.iter().filter(|f| root.join(f).is_file()).count()
}

/// `(appVersion, data.shared)`; `None` when the profile cannot be read.
fn profile(root: &Path, name: &str) -> Option<(String, bool)> {
    let text = std::fs::read_to_string(root.join("profiles").join(name).join("profile.json"))
        .map_err(|e| crate::applog::warn(format!("pw-repo: the profile of {name} could not be read: {:?}", e.kind())))
        .ok()?;
    let value = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok();
    let Some(Value::Object(p)) = value else {
        crate::applog::warn(format!("pw-repo: the profile of {name} is not a JSON object"));
        return None;
    };
    let version = p.get("appVersion").and_then(Value::as_str).unwrap_or_default().to_string();
    let shared = p.get("data").and_then(|d| d.get("shared")).and_then(Value::as_bool).unwrap_or(false);
    Some((version, shared))
}

/// The repo's environments, sorted by name. A folder whose name the repo
/// would not accept is left out.
pub fn list(root: &Path) -> Vec<RepoEnvironment> {
    if root.as_os_str().is_empty() {
        return Vec::new();
    }
    let Ok(folders) = std::fs::read_dir(root.join("profiles")) else { return Vec::new() };
    let mut out: Vec<RepoEnvironment> = folders
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| is_name(name))
        .map(|name| {
            let read = profile(root, &name);
            let state = match (settings_files(root, &name), &read) {
                (0, _) => EnvState::NoFile,
                (1, Some(_)) => EnvState::Ready,
                (1, None) => EnvState::BadProfile,
                _ => EnvState::TwoFiles,
            };
            let (version, shared) = read.unwrap_or_default();
            RepoEnvironment { name, state, version, shared }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The environment `name`, if a command can run in it.
pub fn ready(root: &Path, name: &str) -> Result<RepoEnvironment, String> {
    if name.is_empty() {
        return Err(NONE_CHOSEN.to_string());
    }
    let env = list(root).into_iter().find(|e| e.name == name).ok_or_else(|| UNKNOWN.to_string())?;
    match env.state {
        EnvState::Ready => Ok(env),
        EnvState::NoFile => Err(format!("{name} is not set up here: the repo has no settings file for it.")),
        EnvState::TwoFiles => Err(format!("{name} has two settings files in the repo, and the repo refuses that. Keep one of them.")),
        EnvState::BadProfile => Err(format!("{name} has a profile that cannot be read. Check its profile.json in the repo.")),
    }
}
