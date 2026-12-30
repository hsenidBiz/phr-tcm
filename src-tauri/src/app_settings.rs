//! The app's own settings: whether closing the main window keeps it running
//! in the tray, whether the one-time notice about that has been shown,
//! whether this install takes beta builds, and whether the sign-in is kept
//! between launches.
//!
//! Rust owns them, not the webview's storage, because they are needed
//! before any page loads (the close handler, the update check at launch)
//! and by code that has no page at all. One small file in the app data dir,
//! beside `extras.json` - and like that one, not `crate::cache`, which is
//! wiped when a different account signs in: these belong to the machine.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::pw_repo::kind::RepoKind;
use crate::browser::viewport::{PageSize, DEFAULT_PAGE};

const FILE: &str = "app-settings.json";

/// How much of Auto Test a person sees: Basic keeps to the everyday path,
/// Advanced shows everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AutorunMode {
    Simple,
    Advanced,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct AppSettings {
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// The "still running in the tray" notice has been shown once.
    pub close_notice_shown: bool,
    /// Update checks include beta (prerelease) builds.
    pub beta_updates: bool,
    /// Experimental features (skills, and later the Test Case Generator) are shown. Off by default.
    pub experimental: bool,
    /// A start at sign-in (Start with Windows) stays hidden in the tray
    /// instead of opening the window.
    pub start_minimized: bool,
    /// What older versions kept for the whole machine: AI tools run
    /// `db_query` without asking. It belongs to each environment now
    /// (`environments::Environment::db_auto_approve`); this is read only to
    /// give it, once, to the environment active at the time (`env_list`),
    /// and is then cleared. Nothing else reads it.
    pub db_auto_approve: bool,
    /// Stay signed in: the sign-in is kept in Windows Credential Manager
    /// and a launch goes straight in while Microsoft still accepts it
    /// (`crate::saved_session`). Off: every launch signs in in the browser.
    pub stay_signed_in: bool,
    /// Folder of the PHR-PLAYWRIGHT-AUTOMATION clone Auto Test scripts export
    /// into. Empty until the person picks one.
    pub playwright_clone: String,
    /// Folder of the PHR-QADEV-AUTOMATION clone, the new repo. Used by the
    /// Playwright tab's new-repo screens only.
    pub playwright_new_clone: String,
    /// The new repo's environment commands run in; empty until one is chosen.
    pub playwright_new_env: String,
    /// Which of the two repos the Playwright tab shows.
    pub playwright_shown: RepoKind,
    /// Auto Test pauses briefly on each element before it clicks, fills or
    /// drags (the outline is drawn either way), in a watched run and in the supervised
    /// browser, which covers the recording sign-in replays and the AI
    /// bridge's discovery and try-an-action paths too
    /// (`Timing::supervised`). Off skips the pause. An unwatched run never
    /// pauses.
    pub autorun_highlight: bool,
    /// Keep a video of an unattended Auto Test case that failed or was
    /// blocked (`browser::recording`). Off by default: a recording is only
    /// made while it is on, and a case that passes keeps none. A machine-wide
    /// choice like the highlight, read once when a run starts.
    pub autorun_failed_video: bool,
    /// The failed-case video switch was set by a person (not left at its
    /// default), so switching Auto Test on never overrides it.
    pub autorun_failed_video_set: bool,
    /// API Templates was switched on or off by a person, so switching Auto
    /// Run on never overrides it.
    pub api_templates_set: bool,
    /// Auto Test has been on at some point (or left files behind). Once
    /// true it never goes back; it decides whether a switch-on is the first.
    pub auto_run_ever_on: bool,
    /// Basic or Advanced Auto Test; `None` until one is picked or settled.
    pub autorun_mode: Option<AutorunMode>,
    /// App-wide Basic mode; `None` until it is settled at start-up.
    #[serde(default)]
    pub app_simple_mode: Option<bool>,
    /// Whether the webview's old per-screen switch markers have been looked
    /// at once (a new install has none to look at).
    #[serde(default)]
    pub switch_markers_migrated: bool,
    /// The page every browser the app drives shows (`browser::viewport`).
    /// A missing, unreadable or out-of-range value reads as the default, and
    /// leaves the rest of the file alone.
    pub page_size: PageSize,
    /// How many Auto Test browsers may be open at once, the main one
    /// included: `MIN_AUTORUN_BROWSERS..=MAX_AUTORUN_BROWSERS`. Read through
    /// `autorun_browser_limit`, which clamps, so a hand-edited value is safe.
    pub autorun_browsers: u8,
    /// The folders the test case generation skill is set up for
    /// (`skill_folders`). A bad stored list reads as empty.
    pub skill_folders: Vec<crate::skill_folders::SkillFolder>,
    /// "Let the assistant switch environments" (to test environments only).
    /// On unless the person turns it off; no tool changes it.
    pub assistant_env_switch: bool,
}

/// The fewest Auto Test browsers that can be allowed at once.
pub const MIN_AUTORUN_BROWSERS: u8 = 1;
/// The most: the main browser and every extra slot (`autorun::slots::SLOT_COUNT`).
pub const MAX_AUTORUN_BROWSERS: u8 = 8;
/// What a fresh install allows.
pub const DEFAULT_AUTORUN_BROWSERS: u8 = 5;

/// `n` held to the allowed range.
pub fn clamp_autorun_browsers(n: u8) -> u8 {
    n.clamp(MIN_AUTORUN_BROWSERS, MAX_AUTORUN_BROWSERS)
}

/// How many Auto Test browsers may be open at once, as the settings say now.
pub fn autorun_browser_limit() -> u8 {
    clamp_autorun_browsers(current().autorun_browsers)
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            close_notice_shown: false,
            beta_updates: false,
            experimental: false,
            start_minimized: true,
            db_auto_approve: false,
            stay_signed_in: true,
            playwright_clone: String::new(),
            playwright_new_clone: String::new(),
            playwright_new_env: String::new(),
            playwright_shown: RepoKind::Current,
            autorun_highlight: true,
            autorun_failed_video: false,
            autorun_failed_video_set: false,
            api_templates_set: false,
            auto_run_ever_on: false,
            autorun_mode: None,
            app_simple_mode: None,
            switch_markers_migrated: false,
            page_size: DEFAULT_PAGE,
            autorun_browsers: DEFAULT_AUTORUN_BROWSERS,
            skill_folders: Vec::new(),
            assistant_env_switch: true,
        }
    }
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static CURRENT: Mutex<Option<AppSettings>> = Mutex::new(None);

/// What `dir` holds. Missing, unreadable or the wrong shape all read as the
/// defaults - never an error. Unknown fields are ignored and missing ones
/// take their default (`#[serde(default)]`).
pub fn load(dir: &Path) -> AppSettings {
    std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(without_unusable_page_size)
        .map(without_unusable_browser_limit)
        .map(without_unusable_skill_folders)
        .map(without_unusable_shown_repo)
        .and_then(|v| serde_json::from_value::<AppSettings>(v).ok())
        .unwrap_or_default()
}

/// `settings` with `page_size` dropped when it is not a size this build
/// accepts (the wrong shape, or outside `MIN_PAGE..=MAX_PAGE`), so it reads
/// as the default - a hand-edited file must not cost the person their other
/// settings.
fn without_unusable_page_size(mut settings: serde_json::Value) -> serde_json::Value {
    if let Some(map) = settings.as_object_mut() {
        let usable = map.get("page_size").is_none_or(|v| serde_json::from_value::<PageSize>(v.clone()).is_ok_and(PageSize::in_range));
        if !usable {
            map.remove("page_size");
        }
    }
    settings
}

/// `settings` with `autorun_browsers` dropped when it is not a whole number
/// from 0 to 255 (a string, a negative, 300...), so it reads as the default
/// instead of failing the whole file; `autorun_browser_limit` clamps the rest.
fn without_unusable_browser_limit(mut settings: serde_json::Value) -> serde_json::Value {
    if let Some(map) = settings.as_object_mut() {
        let usable = map.get("autorun_browsers").is_none_or(|v| v.as_u64().is_some_and(|n| n <= u64::from(u8::MAX)));
        if !usable {
            map.remove("autorun_browsers");
        }
    }
    settings
}

/// `settings` with `playwright_shown` dropped when it names no repo this
/// build knows, so it reads as the default.
fn without_unusable_shown_repo(mut settings: serde_json::Value) -> serde_json::Value {
    if let Some(map) = settings.as_object_mut() {
        let usable = map.get("playwright_shown").is_none_or(|v| serde_json::from_value::<RepoKind>(v.clone()).is_ok());
        if !usable {
            map.remove("playwright_shown");
        }
    }
    settings
}

/// `settings` with `skill_folders` cut down to the entries that read as a
/// folder with a path; a non-list drops the key. The other settings stay.
fn without_unusable_skill_folders(mut settings: serde_json::Value) -> serde_json::Value {
    if let Some(map) = settings.as_object_mut() {
        if let Some(v) = map.remove("skill_folders") {
            if let Some(items) = v.as_array() {
                let kept: Vec<serde_json::Value> = items
                    .iter()
                    .filter(|i| serde_json::from_value::<crate::skill_folders::SkillFolder>((*i).clone()).is_ok_and(|f| !f.path.trim().is_empty()))
                    .cloned()
                    .collect();
                map.insert("skill_folders".into(), serde_json::Value::Array(kept));
            }
        }
    }
    settings
}

/// Write `s` into `dir` (created if missing), atomically.
pub fn save(dir: &Path, s: &AppSettings) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    let body = serde_json::to_string(s).map_err(|e| e.to_string())?;
    crate::ai_tools::atomic_write(&dir.join(FILE), &body)
}

/// Called once from setup with the app data dir.
pub fn init(dir: PathBuf) {
    *CURRENT.lock().unwrap() = Some(load(&dir));
    let _ = DIR.set(dir);
}

/// The settings as this process last loaded or saved them. The defaults
/// before `init` (the `--mcp` proxy never runs setup).
pub fn current() -> AppSettings {
    CURRENT.lock().unwrap().clone().unwrap_or_default()
}

/// Change the settings and save them. On a failed save the in-memory copy
/// is left as it was, so the app never acts on a choice that was not kept.
pub fn update(f: impl FnOnce(&mut AppSettings)) -> Result<AppSettings, String> {
    let dir = DIR.get().ok_or_else(|| "settings are not available yet".to_string())?;
    let mut next = current();
    f(&mut next);
    save(dir, &next)?;
    *CURRENT.lock().unwrap() = Some(next.clone());
    Ok(next)
}
