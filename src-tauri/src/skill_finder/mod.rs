//! Skill Finder: picks the Claude Code plugins that suit a person's role.
//! phr-foundry's kits and the owner's picks are built in; Anthropic's list is
//! read from GitHub to browse; adding and removing is the `claude` CLI's.

use serde::{Deserialize, Serialize};

pub mod catalogue;
pub mod claude_plugins;
pub mod describe;
pub mod install;
pub mod listing;
pub mod official;

/// The roles the Skill Finder asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
pub enum Profile {
    Developer,
    BusinessAnalyst,
    Dba,
    Qa,
}

/// Every profile, in the order the screen shows them.
pub const ALL_PROFILES: [Profile; 4] =
    [Profile::Developer, Profile::BusinessAnalyst, Profile::Dba, Profile::Qa];

/// What the Skill Finder knows about the `claude` CLI. `desktop` says the copy
/// in use is the one Claude Desktop carries.
#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
#[serde(tag = "kind")]
pub enum ClaudeState {
    Missing,
    TooOld { version: String, desktop: bool },
    Unreadable,
    Ready { version: String, desktop: bool },
}

/// How one plugin's add or remove ended. `message` is the sentence the
/// screen shows. `needs_terminal` says the plugin can only be added from a
/// terminal; `terminal_command` is what to type there, when there is a
/// `claude` to type (not with only Claude Desktop).
#[derive(Clone, Debug, PartialEq, Serialize, specta::Type)]
pub struct InstallOutcome {
    pub plugin: String,
    pub marketplace: String,
    pub ok: bool,
    pub message: String,
    pub terminal_command: Option<String>,
    pub needs_terminal: bool,
}

pub const CLAUDE_MISSING: &str =
    "Neither Claude Code nor Claude Desktop was found on this computer. Install either one, then choose Refresh.";
pub const TOO_OLD: &str = "Update Claude Code to add skills from here.";
pub const TOO_OLD_DESKTOP: &str = "Update Claude Desktop to add skills from here.";
pub const UNREADABLE: &str =
    "Claude Code didn't answer, so TCM can't tell which skills are added. Settings → Logs has the details.";
pub const BUSY: &str = "Another skill is being added or removed. Try again when it finishes.";
pub const UNKNOWN_TARGET: &str = "That skill isn't one TCM can add.";

pub fn marketplace_failed(repo: &str, plugin: &str) -> String {
    format!("The {repo} marketplace could not be added to Claude Code, so {plugin} was not added. Settings → Logs has the details.")
}
pub fn add_failed(plugin: &str) -> String {
    format!("{plugin} could not be added to Claude Code. Settings → Logs has the details.")
}
pub fn remove_failed(plugin: &str) -> String {
    format!("{plugin} could not be removed from Claude Code. Settings → Logs has the details.")
}
pub fn timed_out(plugin: &str) -> String {
    format!("Claude Code took too long with {plugin}, so TCM stopped waiting. Settings → Logs has the details.")
}
pub fn needs_terminal(plugin: &str) -> String {
    format!("{plugin} runs its own install command, so add it from a terminal:")
}
/// With only Claude Desktop there may be no `claude` to type, so no command.
pub fn needs_terminal_desktop(plugin: &str) -> String {
    format!("{plugin} runs its own install command, so it can only be added from Claude Code in a terminal.")
}
pub fn added(plugin: &str) -> String {
    format!("Added {plugin}.")
}
pub fn removed(plugin: &str) -> String {
    format!("Removed {plugin}.")
}
