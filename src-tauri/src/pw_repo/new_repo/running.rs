//! Running the new repo's tests: `chromium` with a run list, after the same
//! dry count as the current repo's, with the run's reports sent to the app's
//! own folder.
//!
//! Re-run failures takes the failed tests of this environment's newest report
//! and runs them as picks. Playwright's `--last-failed` is not used: its
//! record is one for all environments, and it runs everything when the record
//! is missing.
//!
//! **Always `--project=chromium`, never `--no-deps`**: the run list then runs
//! the picks and the stages they depend on, and nothing else. TCM writes
//! nothing in the repo; what Playwright and the repo's own reporter write
//! during a run is theirs.

use super::listing::{self, PROJECT, SPECS};
use super::{environments, reports};
use crate::pw_repo::ask::Ask;
use crate::pw_repo::process::{self, Launch, RepoRun, Sink};
use crate::pw_repo::runner::{
    self, BrowserMode, ListedTest, Planned, RunAction, RunOptions, RunPreview, RunStart, Target, TestTree, Widened, NOTHING_FAILED, NOTHING_PICKED,
};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Builds the launch for Playwright arguments with the variables a run sets:
/// in the app `Launch::new_repo`, in the tests a fake.
pub type Starter<'a> = &'a dyn Fn(&[String], Vec<(String, OsString)>) -> Result<Launch, String>;

/// `launch` for a listing or a dry count, which set nothing.
pub(super) fn plain(launch: Starter<'_>) -> impl Fn(&[String]) -> Result<Launch, String> + '_ {
    move |args| launch(args, vec![])
}

/// The repo's own reporter first, then the output lines and the two reports.
const REPORTERS: &str = "--reporter=./tests/reporters/run-log.ts,line,html,json";

pub const NO_TESTS_HERE: &str = "No tests found. The repo lists no test that can be run in this environment.";
pub const NOT_RUNNABLE_PICKED: &str = "A ticked test changes a setting for the whole environment or signs in by itself, so it cannot be run on its own. Clear its tick, then run again.";
pub const SETUP_FAILED_LAST: &str =
    "What failed last time was sign-in or another setup step, not a test. Use Run picked instead.";
pub const REPORT_UNREADABLE: &str =
    "The last run's report could not be read, so what failed is not known. Use Run picked instead.";
pub const RUN_LIST_NOT_WRITTEN: &str = "The run list could not be written, so nothing was run. Settings → Logs has the details.";
pub const NOT_A_RUN: &str = "That is not a run of the repo.";

pub const NONE_CAN_RUN_AGAIN: &str = "The tests that failed last time are no longer in the repo's list, or can no longer be run on their own, so nothing was run. Use Run picked instead.";

/// The warning for failed tests a re-run cannot take.
pub fn left_out(n: usize) -> String {
    let (tests, are, they) = if n == 1 { ("test", "is", "it was") } else { ("tests", "are", "they were") };
    format!("{n} {tests} that failed last time {are} no longer in the list or can no longer be run alone, so {they} left out.")
}

// ---- Run ids ------------------------------------------------------------------

/// A run's id in the repo's own format: `YYYYMMDDTHHMMSSZ-<6 hex>`, UTC.
pub fn new_run_id(now: chrono::DateTime<chrono::Utc>) -> String {
    let random: [u8; 3] = rand::random();
    let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{hex}", now.format("%Y%m%dT%H%M%SZ"))
}

/// Whether `id` is exactly that format. Every id read back (a file name, the
/// webview) is checked: it goes into folder names and a command people copy.
pub fn is_run_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 23
        && b.iter().enumerate().all(|(i, c)| match i {
            8 => *c == b'T',
            15 => *c == b'Z',
            16 => *c == b'-',
            17.. => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
            _ => c.is_ascii_digit(),
        })
}

/// The repo's command that removes what run `run` left behind.
pub fn cleanup_command(run: &RepoRun) -> String {
    format!("node scripts/setup/cleanup.mjs remove --run {} --apply --env {}", run.run_id, run.env)
}

// ---- The plan -----------------------------------------------------------------

/// `run_args` for `chromium`, with the reporters on a run.
fn args(target: Target, list: bool, mode: BrowserMode) -> Result<Vec<String>, String> {
    let mut args = runner::run_args(&[PROJECT.to_string()], target, list, mode, &RunOptions::default())?;
    if !list {
        args.push(REPORTERS.to_string());
    }
    Ok(args)
}

/// Works out a run of `action` over `tree`, with the run list at
/// `list_path`.
pub fn plan(
    clone: &Path,
    env: &str,
    tree: &TestTree,
    picked: &[String],
    action: RunAction,
    mode: BrowserMode,
    list_path: &str,
) -> Result<Planned, String> {
    let all = &tree.tests;
    let runnable: Vec<ListedTest> = all.iter().filter(|t| t.not_runnable.is_none()).cloned().collect();
    if runnable.is_empty() {
        return Err(NO_TESTS_HERE.to_string());
    }
    let mut warnings = Vec::new();
    let selection: HashSet<String> = match action {
        RunAction::All => runnable.iter().map(|t| t.id.clone()).collect(),
        RunAction::Picked => picked.iter().cloned().collect(),
        RunAction::Failed => {
            let last = reports::last_failures(clone, env).ok_or_else(|| NOTHING_FAILED.to_string())?;
            if last.setup_failed {
                return Err(SETUP_FAILED_LAST.to_string());
            }
            let failed = last.tests.ok_or_else(|| REPORT_UNREADABLE.to_string())?;
            if failed.is_empty() {
                return Err(NOTHING_FAILED.to_string());
            }
            let can: HashSet<String> = runnable.iter().filter(|t| failed.contains(&t.id)).map(|t| t.id.clone()).collect();
            if can.is_empty() {
                return Err(NONE_CAN_RUN_AGAIN.to_string());
            }
            if can.len() < failed.len() {
                warnings.push(left_out(failed.len() - can.len()));
            }
            can
        }
    };
    if action == RunAction::Picked {
        let known: HashMap<&str, bool> = all.iter().map(|t| (t.id.as_str(), t.not_runnable.is_none())).collect();
        let missing = selection.iter().filter(|id| !known.contains_key(id.as_str())).count();
        if missing > 0 {
            return Err(runner::missing_ticks(missing));
        }
        if selection.iter().any(|id| known.get(id.as_str()) == Some(&false)) {
            return Err(NOT_RUNNABLE_PICKED.to_string());
        }
    }
    let list = runner::build_test_list(&runnable, &selection);
    if list.lines.is_empty() {
        return Err(NOTHING_PICKED.to_string());
    }
    let widened = widened(&runnable, &selection, action, list.expected.len());
    let target = Target::TestList(list_path);
    Ok(Planned {
        run_list: Some(runner::render_test_list(&list.lines, &list.projects, mode)),
        args: args(target, false, mode)?,
        dry_args: Some(args(target, true, mode)?),
        expected: list.expected.len(),
        warnings: warnings.into_iter().chain(list.warnings).collect(),
        widened,
    })
}

/// Whether the run list takes more than `selection`, and why: a title with a
/// delimiter in it cannot be named there, so its whole file runs.
fn widened(runnable: &[ListedTest], selection: &HashSet<String>, action: RunAction, runs: usize) -> Option<Widened> {
    let picked: Vec<&ListedTest> = runnable.iter().filter(|t| selection.contains(&t.id)).collect();
    if runs <= picked.len() {
        return None;
    }
    let angle = picked.iter().any(|t| t.title_path.iter().any(|p| p.contains('>')));
    let mark = if angle { '>' } else { '\u{203A}' };
    let whose = if action == RunAction::Failed { "a failed test's" } else { "a picked" };
    Some(Widened {
        picked: picked.len() as u32,
        reason: format!("{whose} title contains {mark} and Playwright can only run its whole file"),
    })
}

/// How many tests under `specs/` a dry count lists for `chromium`: the stages
/// it lists with them are not counted.
pub fn count_matches(raw: &str) -> Result<usize, String> {
    Ok(runner::specs_of(&runner::parse_list_stdout(raw)?)
        .iter()
        .filter(|s| s.file.starts_with(SPECS) && s.tests.iter().any(|(p, _)| p == PROJECT))
        .count())
}

// ---- Running ------------------------------------------------------------------

/// The listing and the plan over it, with run `id`'s own run list.
#[allow(clippy::too_many_arguments)]
fn planned(
    clone: &Path,
    env: &str,
    id: &str,
    picked: &[String],
    action: RunAction,
    mode: BrowserMode,
    ask: Option<&Ask>,
    show: &Sink,
    launch: Starter,
) -> Result<(Planned, PathBuf), String> {
    let tree = listing::list(clone, env, false, ask, show, launch)?;
    let list_path = reports::run_list_path(clone, id)?;
    let p = plan(clone, env, &tree, picked, action, mode, &list_path.to_string_lossy())?;
    Ok((p, list_path))
}

/// The run list and command a run would use. Writes nothing.
pub fn preview(
    clone: &Path,
    env: &str,
    picked: &[String],
    action: RunAction,
    mode: BrowserMode,
    ask: Option<&Ask>,
    show: &Sink,
    launch: Starter,
) -> Result<RunPreview, String> {
    let (p, _) = planned(clone, env, &new_run_id(chrono::Utc::now()), picked, action, mode, ask, show, launch)?;
    Ask::check(ask)?;
    Ok(RunPreview {
        run_list: p.run_list,
        command: runner::describe_command(&p.args),
        expected: p.expected as u32,
        warnings: p.warnings,
        widened: p.widened,
    })
}

/// The folders and environments a run has started in since the app opened.
fn confirmed() -> std::sync::MutexGuard<'static, Option<HashSet<(String, String)>>> {
    static C: Mutex<Option<HashSet<(String, String)>>> = Mutex::new(None);
    C.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `action` in environment `env`. Without `confirm`, the first run of
/// this folder and environment since the app opened, every Run all, a debug
/// run of more than one test and a run widened past its picks answer
/// `ConfirmRun`, with nothing written. Else
/// the run list, the dry count, then the run under a new id, its reports in
/// the app's own folder.
#[allow(clippy::too_many_arguments)]
pub fn run(
    clone: &Path,
    env: &str,
    picked: &[String],
    action: RunAction,
    mode: BrowserMode,
    confirm: bool,
    ask: Option<&Ask>,
    show: &Sink,
    launch: Starter,
) -> Result<RunStart, String> {
    let _preparing = runner::preparing()?;
    // Every command of this run is its ask's: the dry count and the run too.
    let theirs = |args: &[String], extra| launch(args, extra).map(|l| l.for_ask(ask));
    let launch: Starter = &theirs;
    let shared = environments::ready(clone, env)?.shared;
    let repo_run = RepoRun { run_id: new_run_id(chrono::Utc::now()), env: env.to_string() };
    let id = &repo_run.run_id;
    let (p, list_path) = planned(clone, env, id, picked, action, mode, ask, show, launch)?;
    Ask::check(ask)?;
    let folder = reports::folder(clone)?;
    let started_in = (folder.to_string_lossy().to_string(), env.to_string());
    let first = !confirmed().as_ref().is_some_and(|c| c.contains(&started_in));
    let debug = mode == BrowserMode::Debug;
    if !confirm && (first || action == RunAction::All || (debug && p.expected > 1) || p.widened.is_some()) {
        return Ok(RunStart::ConfirmRun { env: env.to_string(), count: p.expected as u32, shared, debug, widened: p.widened });
    }
    let (Some(text), Some(dry)) = (&p.run_list, &p.dry_args) else { return Err(NOTHING_PICKED.to_string()) };
    let extra = vec![
        ("PW_RUN_ID".to_string(), OsString::from(id)),
        ("PLAYWRIGHT_HTML_OPEN".to_string(), OsString::from("never")),
        ("PLAYWRIGHT_HTML_OUTPUT_DIR".to_string(), folder.join(id).into_os_string()),
        ("PLAYWRIGHT_JSON_OUTPUT_FILE".to_string(), folder.join(format!("{id}.json")).into_os_string()),
    ];
    runner::write_list_file(&list_path, text).map_err(|e| {
        crate::applog::warn(format!("pw-repo: the run list could not be written: {e}"));
        RUN_LIST_NOT_WRITTEN.to_string()
    })?;
    // The dry count, the run's note, the start: a run that does not start
    // leaves neither its note nor its run list.
    let started = runner::dry_count(dry, p.expected, show, &plain(launch), count_matches).and_then(|summary| {
        reports::write_meta(&folder, id, env)?;
        let l = launch(&runner::npx_args(&p.args), extra)?.for_run(id.clone())?;
        Ok((summary, process::start(l.waiting(process::SLOT_WAIT), show.clone())?))
    });
    let (summary, run) = started.inspect_err(|_| reports::forget_run(&folder, id))?;
    confirmed().get_or_insert_with(HashSet::new).insert(started_in);
    reports::trim(&folder, id);
    Ok(RunStart::Started {
        run,
        command: runner::describe_command(&p.args),
        summary,
        warnings: p.warnings,
        repo_run: Some(repo_run),
    })
}
