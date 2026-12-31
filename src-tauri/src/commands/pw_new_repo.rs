//! Choosing between the two Playwright repos; the new repo's environments,
//! overview and coverage; and listing and running its tests
//! (`commands::pw_repo` hands those here).

use crate::app_settings::AppSettings;
use crate::pw_repo::ask::Ask;
use crate::pw_repo::kind::{self, RepoKind};
use crate::pw_repo::new_repo::coverage::{self, Coverage};
use crate::pw_repo::new_repo::environments::{self, RepoEnvironment};
use crate::pw_repo::new_repo::overview::{self, NewRepoOverview};
use crate::pw_repo::new_repo::{listing, running};
use crate::pw_repo::process::{self, Launch, RepoRun, Sink};
use crate::pw_repo::runner::{self, BrowserMode, RunAction, RunPreview, RunStart, TestTree, NOT_THE_CHOSEN_CLONE};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Saves a picked folder as the repo it is, and shows that repo. Nothing is
/// saved for a folder that is neither.
#[tauri::command]
#[specta::specta]
pub async fn choose_playwright_folder(app: tauri::AppHandle, path: String) -> Result<AppSettings, String> {
    let (kind, path) = kind::chosen_folder(&path)?;
    super::app_settings::save_playwright(app, move |s| kind::keep_folder(s, &path, kind)).await
}

/// Which repo the Playwright tab shows.
#[tauri::command]
#[specta::specta]
pub async fn set_playwright_shown(app: tauri::AppHandle, kind: RepoKind) -> Result<AppSettings, String> {
    super::app_settings::save_playwright(app, move |s| {
        s.playwright_shown = kind;
        false
    })
    .await
}

/// The environment the new repo's commands run in; empty for none. Refused
/// unless a command could run in it.
#[tauri::command]
#[specta::specta]
pub async fn set_playwright_new_env(app: tauri::AppHandle, env: String) -> Result<AppSettings, String> {
    if !env.is_empty() {
        let clone = crate::app_settings::current().playwright_new_clone;
        environments::ready(std::path::Path::new(&clone), &env)?;
    }
    super::app_settings::save_playwright(app, move |s| {
        s.playwright_new_env = env;
        false
    })
    .await
}

/// The environments of the new repo at `clone`, which must be the saved one.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_new_environments(clone: String) -> Result<Vec<RepoEnvironment>, String> {
    let _t = crate::pw_repo::timed("pw_new_environments");
    Ok(environments::list(&chosen_new(&clone)?))
}

/// `pw_repo::chosen`, for what only the new repo has.
pub(super) fn chosen_new(clone: &str) -> Result<PathBuf, String> {
    match super::pw_repo::chosen(clone)? {
        (root, RepoKind::New) => Ok(root),
        _ => Err(NOT_THE_CHOSEN_CLONE.to_string()),
    }
}

/// The new repo's specs by module, its environments and its health line.
#[tauri::command(async)]
#[specta::specta]
pub fn pw_new_overview(clone: String) -> Result<NewRepoOverview, String> {
    let _t = crate::pw_repo::timed("pw_new_overview");
    let root = chosen_new(&clone)?;
    let env = crate::app_settings::current().playwright_new_env;
    overview::read(&root, &env, crate::pw_repo::structure::node_found())
}

/// Which test cases have a test. Without an environment the repo's record
/// alone, with nothing started; with one, what that environment would run
/// too, its listing's output to the panel like any other. `refresh` makes
/// the environment's listings again.
#[tauri::command]
#[specta::specta]
pub async fn pw_new_coverage(
    app: tauri::AppHandle,
    clone: String,
    env: Option<String>,
    refresh: bool,
    ask: Option<String>,
) -> Result<Coverage, String> {
    let _t = crate::pw_repo::timed("pw_new_coverage");
    let root = chosen_new(&clone)?;
    let show = super::pw_repo::emitter_for(app, ask.clone(), env.clone());
    let ask = ask.map(|id| Ask::begin(&id));
    tauri::async_runtime::spawn_blocking(move || {
        let start = |args: &[String], extra| {
            let env = env.as_deref().unwrap_or_default();
            Launch::new_repo(&root, env, args, extra, process::resolve_here).map(|l| l.waiting(process::SLOT_WAIT))
        };
        coverage::read(&root, env.as_deref(), refresh, ask.as_ref(), &show, &start)
    })
    .await
    .map_err(|_| runner::LIST_UNREADABLE.to_string())?
}

/// The command that removes what a stopped run left behind, for the person to
/// copy. Refused for anything but a run id and an environment's name: both
/// come back from the webview and go into a command line.
#[tauri::command]
#[specta::specta]
pub fn pw_cleanup_command(run_id: String, env: String) -> Result<String, String> {
    crate::pw_repo::ensure_offered(crate::modules::on(crate::modules::Module::Playwright))?;
    if !running::is_run_id(&run_id) || !environments::is_name(&env) {
        return Err(running::NOT_A_RUN.to_string());
    }
    Ok(running::cleanup_command(&RepoRun { run_id, env }))
}

/// Runs `body` off the async workers with the clone's path, the environment
/// and a starter for `npx playwright …` there. With `wait`, each start waits
/// for a short command to free the slot.
async fn blocking<T: Send + 'static>(
    clone: PathBuf,
    env: Option<String>,
    wait: bool,
    body: impl FnOnce(&Path, &str, running::Starter) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let env = env.filter(|e| !e.is_empty()).ok_or_else(|| environments::NONE_CHOSEN.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let wait = if wait { process::SLOT_WAIT } else { Duration::ZERO };
        let start = |args: &[String], extra| Launch::new_repo(&clone, &env, args, extra, process::resolve_here).map(|l| l.waiting(wait));
        body(&clone, &env, &start)
    })
    .await
    .map_err(|_| process::COULD_NOT_START.to_string())?
}

pub(super) async fn list(clone: PathBuf, env: Option<String>, refresh: bool, ask: Option<Ask>, show: Sink) -> Result<TestTree, String> {
    blocking(clone, env, true, move |clone, env, start| listing::list(clone, env, refresh, ask.as_ref(), &show, start)).await
}

pub(super) async fn run(
    clone: PathBuf,
    env: Option<String>,
    picked: Vec<String>,
    action: RunAction,
    mode: BrowserMode,
    confirm: bool,
    ask: Option<Ask>,
    show: Sink,
) -> Result<RunStart, String> {
    blocking(clone, env, false, move |clone, env, start| {
        running::run(clone, env, &picked, action, mode, confirm, ask.as_ref(), &show, start)
    })
    .await
}

pub(super) async fn preview(
    clone: PathBuf,
    env: Option<String>,
    picked: Vec<String>,
    action: RunAction,
    mode: BrowserMode,
    ask: Option<Ask>,
    show: Sink,
) -> Result<RunPreview, String> {
    blocking(clone, env, false, move |clone, env, start| {
        running::preview(clone, env, &picked, action, mode, ask.as_ref(), &show, start)
    })
    .await
}
