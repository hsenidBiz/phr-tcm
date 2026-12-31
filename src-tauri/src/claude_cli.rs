//! Where the Claude Code CLI is, and the two home folders the AI-tool code
//! keys off. One locator, shared by registering tools and the Skill Finder.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A console window would flash on every `where` without this.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn home_dir() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default()
}

pub fn appdata_dir() -> String {
    std::env::var("APPDATA").unwrap_or_default()
}

pub fn local_appdata_dir() -> String {
    std::env::var("LOCALAPPDATA").unwrap_or_default()
}

/// Claude Desktop's data folders where newer packaged builds keep them:
/// `<localappdata>\Claude-Data\claude_<suffix>`, sorted by name. Empty when
/// there is none.
pub fn desktop_data_dirs(localappdata: &str) -> Vec<PathBuf> {
    if localappdata.is_empty() {
        return vec![];
    }
    let mut dirs = folders_in(&Path::new(localappdata).join("Claude-Data"));
    dirs.retain(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("claude"))
    });
    dirs
}

/// The Claude Code CLI's absolute path, or None when it is not where the
/// installers put it. See `ai_tools::claude_cli_candidates` for why this
/// does not simply trust PATH.
pub fn at_install_paths() -> Option<PathBuf> {
    crate::ai_tools::claude_cli_candidates(&home_dir(), &appdata_dir())
        .into_iter()
        .find(|p| p.is_file())
}

/// The first runnable line (`.exe`, `.cmd` or `.bat`) of `where claude`'s
/// output. `where` honours PATHEXT, so this finds the npm `.cmd` shim as
/// well as a native `.exe`; the extension-less npm script is skipped.
pub fn pick_from_where(stdout: &str) -> Option<PathBuf> {
    stdout
        .lines()
        .map(str::trim)
        .find(|l| {
            let l = l.to_ascii_lowercase();
            l.ends_with(".exe") || l.ends_with(".cmd") || l.ends_with(".bat")
        })
        .map(PathBuf::from)
}

/// `claude` as PATH resolves it. `Command::new("claude")` alone would only
/// look for `claude.exe`.
pub fn on_path() -> Option<PathBuf> {
    let mut command = Command::new("where");
    command.arg("claude");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| pick_from_where(&String::from_utf8_lossy(&o.stdout)))
}

/// A folder entry that is itself a directory (a link to one is not).
fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

fn is_real_file(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

/// The folders directly inside `dir`, by name. Links are left out.
fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_real_dir(p)).collect();
    out.sort();
    out
}

/// The folders of one `claude-code` folder that are named as a version.
fn versions_in(root: &Path) -> Vec<(semver::Version, PathBuf)> {
    folders_in(root)
        .into_iter()
        .filter_map(|p| Some((semver::Version::parse(p.file_name()?.to_str()?).ok()?, p)))
        .collect()
}

/// A version folder's `claude.exe`, held directly or one folder further down.
fn claude_in(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("claude.exe");
    if is_real_file(&direct) {
        return Some(direct);
    }
    folders_in(dir).into_iter().map(|sub| sub.join("claude.exe")).find(|p| is_real_file(p))
}

/// The copy of Claude Code that Claude Desktop keeps for itself: under
/// `%APPDATA%`, in its moved data folder under `%LOCALAPPDATA%\Claude-Data`, or
/// in a packaged app's private copy of `%APPDATA%`. Anthropic does not
/// document this layout, so it is only ever the last place looked.
pub fn at_desktop_app(appdata: &str, localappdata: &str) -> Option<PathBuf> {
    let code = |roaming: &Path| roaming.join("Claude").join("claude-code");
    let mut roots = vec![];
    if !appdata.is_empty() {
        roots.push(code(Path::new(appdata)));
    }
    roots.extend(desktop_data_dirs(localappdata).into_iter().map(|dir| dir.join("claude-code")));
    if !localappdata.is_empty() {
        for package in folders_in(&Path::new(localappdata).join("Packages")) {
            let claude = package.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Claude_"));
            if claude {
                roots.push(code(&package.join("LocalCache").join("Roaming")));
            }
        }
    }
    // Newest first across every folder. The sort keeps the order of equals,
    // so on the same version the `%APPDATA%` copy stays ahead.
    let mut versions: Vec<_> = roots.iter().flat_map(|root| versions_in(root)).collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.iter().find_map(|(_, dir)| claude_in(dir))
}

/// Claude Code as found, and whether it is Claude Desktop's copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub program: PathBuf,
    pub desktop: bool,
}

/// Logged when no place holds it. It names kinds of place only: a path here
/// would carry the person's user name into a bug report.
pub const NOT_FOUND_LOG: &str =
    "skill finder: Claude Code was not found (looked in its install folder, on PATH and in Claude Desktop)";

/// The first of the three places that has it, looking no further than needed.
pub fn first_of(
    installed: impl FnOnce() -> Option<PathBuf>,
    on_path: impl FnOnce() -> Option<PathBuf>,
    desktop: impl FnOnce() -> Option<PathBuf>,
) -> Option<Found> {
    let found = installed()
        .or_else(on_path)
        .map(|program| Found { program, desktop: false })
        .or_else(|| desktop().map(|program| Found { program, desktop: true }));
    if found.is_none() {
        crate::applog::warn(NOT_FOUND_LOG);
    }
    found
}

/// The install paths first, then PATH, then Claude Desktop's copy. Only the
/// Skill Finder uses this: registering AI tools stays with the first two.
pub fn find() -> Option<Found> {
    first_of(at_install_paths, on_path, || at_desktop_app(&appdata_dir(), &local_appdata_dir()))
}
