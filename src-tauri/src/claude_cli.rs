//! Where the Claude Code CLI is, and the two home folders the AI-tool code
//! keys off. One locator, shared by registering tools and the Skill Finder.

use std::path::PathBuf;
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

/// The install paths first, then PATH.
pub fn find() -> Option<PathBuf> {
    at_install_paths().or_else(on_path)
}
