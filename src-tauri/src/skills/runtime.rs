//! The folders the skill tools work in, for code that has no `AppHandle`
//! (the AI bridge): the skill library, the skill workspaces and the preview
//! pages. Set once, when the app starts.

use std::path::PathBuf;
use std::sync::OnceLock;

/// Answered by the roots until `set_roots` (or `set_pages_root`) ran.
pub const NOT_READY: &str = "Test Case Manager is still starting: try again in a moment.";

static ROOTS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
static PAGES: OnceLock<PathBuf> = OnceLock::new();
static HISTORY: OnceLock<PathBuf> = OnceLock::new();

/// Set the library and workspace folders. Once, at startup; later calls are ignored.
pub fn set_roots(library: PathBuf, work: PathBuf) {
    let _ = ROOTS.set((library, work));
}

/// The folder skills are installed under.
pub fn library_root() -> Result<PathBuf, String> {
    ROOTS.get().map(|r| r.0.clone()).ok_or_else(|| NOT_READY.to_string())
}

/// The folder holding every feature's workspace.
pub fn work_root() -> Result<PathBuf, String> {
    ROOTS.get().map(|r| r.1.clone()).ok_or_else(|| NOT_READY.to_string())
}

/// Set the preview pages folder. Once, at startup; later calls are ignored.
pub fn set_pages_root(dir: PathBuf) {
    let _ = PAGES.set(dir);
}

/// The folder holding the preview pages; `NOT_READY` until `set_pages_root` ran.
pub fn pages_root() -> Result<PathBuf, String> {
    PAGES.get().cloned().ok_or_else(|| NOT_READY.to_string())
}

/// Set the folder cleared workspaces move into. Once, at startup; later calls are ignored.
pub fn set_history_root(dir: PathBuf) {
    let _ = HISTORY.set(dir);
}

/// The History folder; `NOT_READY` until `set_history_root` ran.
pub fn history_root() -> Result<PathBuf, String> {
    HISTORY.get().cloned().ok_or_else(|| NOT_READY.to_string())
}
