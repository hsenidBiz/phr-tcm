//! The Playwright tab's test runner: the same runs `npm run qa` makes, with
//! the same safety, from the app.
//!
//! It mirrors the repo's own `cli/`:
//! - **The tree** (`cli/inventory/`): `npx playwright test --list
//!   --reporter=json --pass-with-no-tests`, flattened and kept only under the
//!   project that owns each spec's folder (`sl/**` under SL, `ph/**` under PH,
//!   `in/**` under IN, `common-components/**` under SL). Each test carries
//!   its ADO id, from the `// ADO <id>` marker above it or, failing that,
//!   from `suites/_generated/index.json` through the raw spec with the same
//!   test title, and its result in the newest report.
//! - **The run list** (`cli/run/test-list-file.mjs`): `.qa-cli/run.list`,
//!   one `[Project] > file` line for a whole spec and one `[Project] > file >
//!   describe > title` line per test otherwise. A title holding a delimiter
//!   cannot be addressed on its own, so its whole spec runs. Written
//!   atomically; it is the only file the runner writes in the clone.
//! - **The dry count** (`cli/run/verify-count.mjs`): the same projects and
//!   run list with `--list`, counted under the owning projects. Any
//!   mismatch with what was picked refuses the run with both numbers: a
//!   `--test-list` that matches nothing exits 0 having run nothing.
//! - **The arguments** (`cli/run/build-argv.mjs`): `--project` per project,
//!   `--test-list` or `--last-failed`, the browser mode, then the options of
//!   `qa-options.json` (`cli/state/`), which is read and never written. A
//!   missing file means the repo's defaults: no option flags at all.
//!
//! Every list, count and run is a repo command (`process`), one at a time.
//!
//! This file holds the shared types and sentences and the run itself:
//! the plan, the preview and the start. `listing` lists the tests,
//! `options` reads `qa-options.json`, `run_list` makes the run list and
//! the arguments, `reports` reads what earlier runs left.
//!
//! The new repo (`pw_repo::new_repo`) lists, plans and keeps its reports its
//! own way, and shares the types, the run list, the dry count and the one
//! run being prepared at a time from here.

mod listing;
mod options;
mod reports;
mod run_list;

use super::process::{self, Launch, RepoRun, RunEvent, Sink};
pub use super::projects::{list_projects, listing_print};
pub use listing::{
    build_tree, count_matches, fingerprint, fingerprint_hash, kept_listing, level_name, list, list_args, marker_above, marker_in,
    parse_list_stdout, test_id, test_titles, to_title,
};
pub(crate) use listing::{files_under, keep_listing, kept_for, load_errors, sort_tree, specs_of, stamp, Spec};
pub use options::{read_options, OptionsRead, RunOptions, TRACE_MODES};
pub use reports::{failed_count, report_index, reports};
pub(crate) use reports::{cached_stats, count, result_of};
pub use run_list::{
    build_test_list, describe_command, explain_mismatch, npx_args, render_test_list, run_args, write_run_list, Target, TestList,
};
pub(crate) use run_list::write_list_file;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// The run list, relative to the clone: the path `qa.mjs` writes and passes.
pub const RUN_LIST: &str = ".qa-cli/run.list";
/// The run options file at the clone's root. Read, never written.
pub const OPTIONS_FILE: &str = "qa-options.json";
/// How long a listing or a dry count may take (the repo's own limit).
pub const LIST_TIMEOUT: Duration = Duration::from_secs(120);

pub const NOTHING_PICKED: &str = "Nothing ticked.";
pub const NOTHING_FAILED: &str = "Nothing failed in the last run.";
pub const NO_TESTS: &str = "No tests found. Nothing under suites has a spec yet.";
pub const LIST_STOPPED: &str = "Listing the tests was stopped before it finished.";
pub const LIST_TIMED_OUT: &str = "Playwright did not finish listing the tests within 2 minutes, so it was stopped.";
pub const LIST_UNREADABLE: &str = "Playwright's list of the tests could not be read. The output panel shows what it said.";
pub const RUN_LIST_NOT_WRITTEN: &str = "The run list could not be written in the clone. Settings → Logs has the details.";
pub const REPORTS_NOT_READ: &str = "The reports could not be read. Settings → Logs has the details.";
pub const NO_SUCH_REPORT: &str = "That report is not in the clone's reports folder.";
pub const REPORT_NOT_OPENED: &str = "The report could not be opened in your browser. Settings → Logs has the details.";

/// The refusal for a second run while one is being prepared.
pub const PREPARING_ALREADY: &str = "Another run is being prepared. Wait for it to start, or stop it, then try again.";
/// The refusal for a clone that is not the one the tab is set to.
pub const NOT_THE_CHOSEN_CLONE: &str = "That folder is not the clone chosen in the Playwright tab. Choose it again, then try again.";

/// Held from a run's listing to its start (see `run`).
static PREPARING: Mutex<()> = Mutex::new(());

/// The refusal for ticked tests the listing no longer has.
pub fn missing_ticks(missing: usize) -> String {
    let what = if missing == 1 { "1 ticked test is".to_string() } else { format!("{missing} ticked tests are") };
    format!("{what} no longer in the repo's list, so nothing was run. Use Refresh above the list, then tick what to run.")
}

/// `asked` (the webview's clone path) if it is `configured` (the app's
/// clone setting), as a path; refused otherwise. Compared without
/// surrounding space, trailing separators, the kind of slash, or case on
/// Windows.
pub fn chosen_clone(asked: &str, configured: &str) -> Result<PathBuf, String> {
    let norm = |p: &str| {
        let p = p.trim().replace('\\', "/");
        let p = p.trim_end_matches('/').to_string();
        if cfg!(windows) { p.to_lowercase() } else { p }
    };
    if configured.trim().is_empty() || norm(asked) != norm(configured) {
        return Err(NOT_THE_CHOSEN_CLONE.to_string());
    }
    Ok(PathBuf::from(configured.trim()))
}

/// Builds the launch for Playwright arguments (`playwright …`): in the app
/// `Launch::repo` with npx, in the tests a fake.
pub type Starter<'a> = &'a dyn Fn(&[String]) -> Result<Launch, String>;

// ---- Types the webview sees ------------------------------------------------

/// A test's result in the newest report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum LastResult {
    Passed,
    Failed,
    Flaky,
    Skipped,
}

/// One listed test, with the levels of the tree it hangs from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ListedTest {
    /// Unique and stable across listings: `["<file>", ...title path]`.
    pub id: String,
    /// The folders from `suites/` to the feature, the feature last.
    pub path: Vec<String>,
    /// The spec's file name without `.spec.ts`.
    pub spec: String,
    /// Relative to `suites/`, with `/`.
    pub file: String,
    pub title: String,
    /// The describe titles, then the test's own.
    pub title_path: Vec<String>,
    pub line: u32,
    /// The project that runs it.
    pub project: String,
    /// The test cases it covers: at most one in the current repo.
    pub ado_ids: Vec<i32>,
    /// Why it cannot be run from here; `None` when it can.
    pub not_runnable: Option<NotRunnable>,
    pub last_result: Option<LastResult>,
}

/// A test of the new repo that only runs with every other test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub enum NotRunnable {
    /// It changes a setting for the whole environment.
    SettingsTest,
    /// It signs in by itself.
    SignInTest,
}

/// The clone's tests, in the tree's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TestTree {
    pub tests: Vec<ListedTest>,
    /// Every project a test belongs to, sorted.
    pub projects: Vec<String>,
    /// The report the results come from, if any.
    pub last_report: Option<String>,
    /// What stopped Playwright loading the tests (two tests with one title,
    /// a file that does not compile): the first line of each, with where it
    /// is. Playwright lists no test at all when there is one, so an empty
    /// tree with these is a failed listing, not a clone without tests.
    pub load_errors: Vec<String>,
}

/// What to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum RunAction {
    /// The ticked tests.
    Picked,
    /// Every test in the tree.
    All,
    /// What failed last time.
    Failed,
}

/// How the browser runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum BrowserMode {
    Hidden,
    Shown,
    /// Playwright's Inspector, paused at the start of every test.
    Debug,
}

impl BrowserMode {
    /// The word `qa` uses for it.
    pub fn word(self) -> &'static str {
        match self {
            BrowserMode::Hidden => "hidden",
            BrowserMode::Shown => "shown",
            BrowserMode::Debug => "debug",
        }
    }
}

/// A run that takes more than was picked: a title with a delimiter in it
/// cannot be named in a run list, so its whole file runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Widened {
    /// How many tests were picked, or had failed.
    pub picked: u32,
    /// Why, to follow "because".
    pub reason: String,
}

/// What a run would do, without doing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RunPreview {
    /// The run list's text; none for the current repo's re-run of failures.
    pub run_list: Option<String>,
    pub command: String,
    /// How many tests it runs.
    pub expected: u32,
    pub warnings: Vec<String>,
    /// The new repo, when it runs more than was picked.
    pub widened: Option<Widened>,
}

/// How a run start was answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind")]
pub enum RunStart {
    /// The run is going: its output comes as `PwOutput`, its end as `PwDone`.
    Started {
        run: u32,
        command: String,
        /// `N selected · N matched`, or how many failures re-run.
        summary: String,
        warnings: Vec<String>,
        /// The new repo's run this is.
        repo_run: Option<RepoRun>,
    },
    /// Debug pauses at every test: `count` tests need `confirm`.
    ConfirmDebug { count: u32 },
    /// The new repo, before a run that needs a yes: `confirm` starts it.
    ConfirmRun {
        env: String,
        count: u32,
        /// Other people use the environment's data.
        shared: bool,
        debug: bool,
        widened: Option<Widened>,
    },
}

/// One archived run's headline numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ReportStats {
    pub passed: u32,
    pub failed: u32,
    pub flaky: u32,
    pub skipped: u32,
    pub duration_ms: u32,
    /// Sign-in or another setup step failed, so no test ran (the new repo).
    pub setup_failed: bool,
}

/// One archived run: a `<runId>/` folder holding an `index.html`, under the
/// clone's `reports/`, or in the app's own folder for the new repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PwReport {
    /// The folder's name: the run's start time (the new repo's in UTC).
    pub run_id: String,
    /// The environment it ran in (the new repo).
    pub env: Option<String>,
    /// From the sibling `<runId>.json`, when it reads.
    pub stats: Option<ReportStats>,
}

/// A run, worked out but not started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub run_list: Option<String>,
    /// Playwright's arguments, after `playwright`.
    pub args: Vec<String>,
    /// For the dry count; none for a re-run of failures.
    pub dry_args: Option<Vec<String>>,
    pub expected: usize,
    pub warnings: Vec<String>,
    /// The new repo, when it runs more than was picked.
    pub widened: Option<Widened>,
}

/// Works out a run of `action` over `tree`.
pub fn plan(clone: &Path, tree: &TestTree, picked: &[String], action: RunAction, mode: BrowserMode, o: &RunOptions) -> Result<Planned, String> {
    if action == RunAction::Failed {
        let failed = failed_count(clone);
        if failed == 0 {
            return Err(NOTHING_FAILED.to_string());
        }
        let args = run_args(&tree.projects, Target::LastFailed, false, mode, o)?;
        return Ok(Planned { run_list: None, args, dry_args: None, expected: failed, warnings: vec![], widened: None });
    }
    if tree.tests.is_empty() {
        return Err(NO_TESTS.to_string());
    }
    let selection: HashSet<String> = match action {
        RunAction::All => tree.tests.iter().map(|t| t.id.clone()).collect(),
        _ => picked.iter().cloned().collect(),
    };
    if action == RunAction::Picked {
        // A ticked test the listing no longer has would silently not run.
        let known: HashSet<&str> = tree.tests.iter().map(|t| t.id.as_str()).collect();
        let missing = selection.iter().filter(|id| !known.contains(id.as_str())).count();
        if missing > 0 {
            return Err(missing_ticks(missing));
        }
    }
    let list = build_test_list(&tree.tests, &selection);
    if list.lines.is_empty() {
        return Err(NOTHING_PICKED.to_string());
    }
    let target = Target::TestList(RUN_LIST);
    Ok(Planned {
        run_list: Some(render_test_list(&list.lines, &list.projects, mode)),
        args: run_args(&list.projects, target, false, mode, o)?,
        dry_args: Some(run_args(&list.projects, target, true, mode, o)?),
        expected: list.expected.len(),
        warnings: list.warnings,
        widened: None,
    })
}

// ---- Running -----------------------------------------------------------------

/// Runs `args` (after `npx`) as a repo command and returns its stdout.
/// stderr goes to `show`, so Playwright's warnings reach the output panel.
pub(crate) fn capture(args: &[String], show: &Sink, launch: Starter) -> Result<String, String> {
    // A listing or a dry count: short, so another short command may wait
    // for it rather than be refused.
    let launched = launch(args)?.brief();
    let (tx, rx) = mpsc::channel::<RunEvent>();
    let tx = Mutex::new(tx);
    let out: Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(e);
    });
    let run = process::start_split(launched, out, show.clone())?;
    let mut deadline = Instant::now() + LIST_TIMEOUT;
    let mut timed_out = false;
    let mut lines = Vec::new();
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(RunEvent::Output { line, .. }) => lines.push(line),
            Ok(RunEvent::Done { run: done, code }) => {
                // The panel hears it end too: a tab opened since knows it.
                show(RunEvent::Done { run: done, code });
                if timed_out {
                    return Err(LIST_TIMED_OUT.to_string());
                }
                let text = lines.join("\n");
                return match code {
                    None => Err(LIST_STOPPED.to_string()),
                    // A load error in one spec still lists the rest.
                    Some(_) if text.contains('{') => Ok(text),
                    Some(c) => Err(format!("Playwright could not list the tests (exit {c}). The output panel shows what it said.")),
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) if !timed_out => {
                timed_out = true;
                let _ = process::stop(run);
                // Done always follows a stop, after the output grace.
                deadline = Instant::now() + process::OUTPUT_GRACE + Duration::from_secs(5);
            }
            Err(_) => return Err(if timed_out { LIST_TIMED_OUT } else { LIST_UNREADABLE }.to_string()),
        }
    }
}

/// The run list and command a run would use. Writes nothing.
pub fn preview(clone: &Path, picked: &[String], action: RunAction, mode: BrowserMode, show: &Sink, launch: Starter) -> Result<RunPreview, String> {
    let tree = list(clone, false, show, launch)?;
    let read = read_options(clone);
    let p = plan(clone, &tree, picked, action, mode, &read.options)?;
    Ok(RunPreview {
        run_list: p.run_list,
        command: describe_command(&p.args),
        expected: p.expected as u32,
        warnings: read.errors.into_iter().chain(p.warnings).collect(),
        widened: None,
    })
}

/// Held from a run's listing to its start: one run is prepared at a time, so
/// no second one rewrites the run list between this one's write, its dry
/// count and its start. An `npm run qa` someone runs on the same clone
/// outside the app is not covered. A run that panicked while preparing leaves
/// nothing to protect: its lock is taken as free.
pub(crate) fn preparing() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    match PREPARING.try_lock() {
        Ok(g) => Ok(g),
        Err(std::sync::TryLockError::Poisoned(p)) => Ok(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => Err(PREPARING_ALREADY.to_string()),
    }
}

/// The dry count: `dry` (after `playwright`) run and counted by `count`. A
/// count that disagrees with `expected` refuses with both numbers; one that
/// agrees gives the run's summary.
pub(crate) fn dry_count(
    dry: &[String],
    expected: usize,
    show: &Sink,
    launch: Starter,
    count: impl FnOnce(&str) -> Result<usize, String>,
) -> Result<String, String> {
    let waits = |a: &[String]| launch(a).map(|l| l.waiting(process::SLOT_WAIT));
    let matched = count(&capture(&npx_args(dry), show, &waits)?)?;
    if matched != expected {
        crate::applog::info(format!("pw-repo: the dry count matched {matched} of {expected}; the run was refused"));
        return Err(explain_mismatch(expected, matched));
    }
    Ok(format!("{expected} selected · {matched} matched"))
}

/// Runs `action`: the run list, the dry count, then the run, its output to
/// `show`. A dry count that disagrees refuses with both numbers and starts
/// nothing more. A debug run of more than one test needs `confirm`.
pub fn run(
    clone: &Path,
    picked: &[String],
    action: RunAction,
    mode: BrowserMode,
    confirm: bool,
    show: &Sink,
    launch: Starter,
) -> Result<RunStart, String> {
    let _preparing = preparing()?;
    let tree = list(clone, false, show, launch)?;
    let read = read_options(clone);
    let p = plan(clone, &tree, picked, action, mode, &read.options)?;
    if mode == BrowserMode::Debug && p.expected > 1 && !confirm {
        return Ok(RunStart::ConfirmDebug { count: p.expected as u32 });
    }
    let summary = match (&p.run_list, &p.dry_args) {
        (Some(text), Some(dry)) => {
            write_run_list(clone, text)?;
            dry_count(dry, p.expected, show, launch, count_matches)?
        }
        _ => format!("Re-running {} failed test(s).", p.expected),
    };
    // A short command (an accounts command) that took the slot after the dry
    // count is waited for rather than refusing a checked run; only this run
    // writes the run list (`PREPARING`), so what it checked is what it runs.
    let launched = launch(&npx_args(&p.args))?.waiting(process::SLOT_WAIT);
    let run = process::start(launched, show.clone())?;
    Ok(RunStart::Started {
        run,
        command: describe_command(&p.args),
        summary,
        warnings: read.errors.into_iter().chain(p.warnings).collect(),
        repo_run: None,
    })
}
