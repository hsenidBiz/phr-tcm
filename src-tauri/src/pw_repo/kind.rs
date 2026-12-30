//! Which of the two repos a folder is. The tab keeps one saved folder for
//! each (`playwright_clone`, `playwright_new_clone`): a command's kind is the
//! saved folder it was asked for.

use super::runner;
use crate::app_settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// PHR-PLAYWRIGHT-AUTOMATION (`Current`) or PHR-QADEV-AUTOMATION (`New`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
pub enum RepoKind {
    #[default]
    Current,
    New,
}

/// The new repo, on a branch TCM cannot read.
pub const WRONG_BRANCH: &str = "That folder is PHR-QADEV-AUTOMATION on a branch with another layout, or only partly pulled. Switch it to the framework/restructure branch and pull, then choose it again.";

/// Neither repo.
pub const NEITHER: &str = "That folder is not a Playwright repo the app knows. PHR-PLAYWRIGHT-AUTOMATION needs playwright.config.ts, suites/_generated/index.json, src/navigation.json and src/users/users.json. PHR-QADEV-AUTOMATION needs playwright.config.ts, tests/specs, profiles and test-cases/coverage-map.json.";

/// The new repo, picked where only the current one goes.
pub const IS_THE_NEW_REPO: &str = "That folder is the new Playwright repo. Choose it on the Playwright tab.";

/// Which repo `root` is. Only looks at names: no file is opened.
pub fn detect(root: &Path) -> Result<RepoKind, String> {
    // An empty path would be looked for under the working directory.
    if root.as_os_str().is_empty() {
        return Err(NEITHER.to_string());
    }
    if crate::pw_export::clone::is_clone(root) {
        return Ok(RepoKind::Current);
    }
    let config = root.join("playwright.config.ts").is_file();
    let layout = root.join("tests/specs").is_dir() && root.join("profiles").is_dir();
    let map = root.join("test-cases/coverage-map.json").is_file();
    if config && layout && map {
        return Ok(RepoKind::New);
    }
    let old_name = !config && root.join("playwright.qa.config.ts").is_file();
    Err(if old_name || (layout && !map) { WRONG_BRANCH } else { NEITHER }.to_string())
}

/// The folder a person picked, ready to save: what it is and its path. A
/// refusal leaves nothing to save.
pub fn chosen_folder(path: &str) -> Result<(RepoKind, String), String> {
    let path = path.trim();
    Ok((detect(Path::new(path))?, path.to_string()))
}

/// Whether the two paths name one folder, as `runner::chosen_clone` compares
/// them.
fn same_folder(a: &str, b: &str) -> bool {
    runner::chosen_clone(a, b).is_ok()
}

/// Saves `path` as `kind`'s folder and shows that repo. The other folder is
/// kept, unless it is this same one: a folder is never saved as both, or the
/// new repo would be read as the current one. A different new-repo folder has
/// its own environments, so the chosen one is cleared.
///
/// Answers whether the agent files need to catch up: the current repo was
/// chosen, or its folder was cleared.
#[must_use]
pub fn keep_folder(s: &mut AppSettings, path: &str, kind: RepoKind) -> bool {
    let before = s.playwright_clone.clone();
    match kind {
        RepoKind::Current => {
            s.playwright_clone = path.to_string();
            if same_folder(path, &s.playwright_new_clone) {
                s.playwright_new_clone.clear();
                s.playwright_new_env.clear();
            }
        }
        RepoKind::New => {
            if !same_folder(path, &s.playwright_new_clone) {
                s.playwright_new_env.clear();
            }
            s.playwright_new_clone = path.to_string();
            if same_folder(path, &s.playwright_clone) {
                s.playwright_clone.clear();
            }
        }
    }
    s.playwright_shown = kind;
    kind == RepoKind::Current || s.playwright_clone != before
}

/// The folder to save as the current repo's when only that is being chosen
/// (`set_playwright_clone`): any folder, but not one that is the new repo.
pub fn current_folder(path: &str) -> Result<String, String> {
    let path = path.trim();
    if detect(Path::new(path)) == Ok(RepoKind::New) {
        return Err(IS_THE_NEW_REPO.to_string());
    }
    Ok(path.to_string())
}

/// `asked` (the webview's path) if it is one of the two saved folders, with
/// which one; refused otherwise (`runner::chosen_clone`).
pub fn which(asked: &str, current: &str, new: &str) -> Result<(PathBuf, RepoKind), String> {
    match runner::chosen_clone(asked, current) {
        Ok(path) => Ok((path, RepoKind::Current)),
        Err(_) => Ok((runner::chosen_clone(asked, new)?, RepoKind::New)),
    }
}
