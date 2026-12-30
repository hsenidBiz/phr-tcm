//! Running whole cases with nobody pressing a button per step.
//!
//! It is handed its browsers and its clock is `Instant`. What it writes is
//! the run file, what a run discovers (filed to the discovery map), and the
//! case scripts themselves when a clean-up guard it ran has fired
//! (`forget_fired_guards` rewrites the script). It never calls Azure
//! DevOps, and it never fills in a verdict: what it thinks is `proposed`,
//! and a person confirms or changes it afterwards.
//!
//! In a project with recorded module paths a case goes the way a tester
//! goes: sign in, click through the menu to the case's module, check it
//! arrived, then run the steps. A project with none runs as it always has.

use super::components::{ran_actions, ComponentFile, Ran};
use super::db_check::{DbRows, DbSource};
use super::nav::{self, Route};
use super::runner::{self, as_action_outcome};
use super::lease::{Held, Holder};
use super::kept_browser::{self, close_kept, KeptBrowser};
use super::{preconditions, quirks, recipe, setup, signin, transient, video_marks};
use super::case_start::{self, Built};
use super::needs_build;
use super::needs_records::RecordValues;
use super::plan::Pause;
use super::network::{Network, WaitEnd, MAX_NETWORK_RERUNS};
use super::{area_learning, closed_errors, store, CasePhases, CaseRecord, CaseScript, LocalRun, NetworkPauseRecord, ResetRecord, StepRecord, StepScript, RESET_CONTINUED, RESET_STOPPED};
use crate::api_templates::gate::StageDb;
use crate::browser::actions::{Action, ActionOutcome};
use crate::browser::cdp::Driver;
use crate::browser::recording;
use crate::browser::save_guard;
use crate::browser::timing::Timing;
use crate::events::ReplayProgress;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const SIGN_IN_STEP: i32 = 0;
/// The runner's own "Go to X" line: after the sign-in, before step 1.
pub const MODULE_STEP: i32 = -1;
/// The reason of a case that was stopped before it finished.
pub const STOPPED_BEFORE_FINISHED: &str = "stopped before it finished";
const AFTER_FAILED_STEP: &str = runner::AFTER_STEP_BEFORE_FAILED;
const AFTER_FAILED_SIGN_IN: &str = "not run: the sign-in failed";
const AFTER_UNREACHED: &str = "not run: the module screen was not reached";
const AFTER_SEEDER_NOT_READY: &str = "not run: the case could not start its performance cycle clean-up";
/// The same, while the module is not offered on this machine: names nothing.
const AFTER_NEEDS_MODULE: &str = "not run: the case needs a module that is not available on this machine";
use super::runner::AFTER_STOP;

/// Added to a failed trip's sentence when the page log had something to
/// say, so the person knows where to look.
pub const PAGE_LOG_NOTE: &str = " What the page was doing then is in Settings, Logs.";

/// A case that never reached its module says only what it could not
/// find; the page's failed and unfinished requests and console errors say
/// why. They go to the application log - what a bug report ships - and
/// not into the run, where a long list would bury the sentence the person
/// reads (PeoplesHR, 2026-10-02: a first case stuck on a spinner).
fn log_the_page<D: Driver>(d: &D, who: &str, out: &mut ActionOutcome) {
    if nav::log_page(d, who, &out.detail) {
        out.detail.push_str(PAGE_LOG_NOTE);
    }
}

/// The run's own trip to the case's module before step 1, as the one
/// outcome its "Go to X" line records: `nav::reach_module` from where the
/// browser is (`from`), then what the page did on the way. A save the
/// module's page sent as it opened is the outcome, with a picture; a trip
/// that failed on the page gets a picture, and the page log goes to the
/// application log under `who`. Shared by the unattended run and the
/// supervised browser's replay to a step (`replay_to`), so the two travel
/// the same way.
pub async fn trip_to_module<D: Driver>(
    d: &mut D,
    root: &Path,
    route: &Route,
    from: nav::TripFrom,
    timing: &Timing,
    who: &str,
    account: Option<&str>,
) -> ActionOutcome {
    trip_to_module_noted(d, root, route, from, timing, None, who, account).await.0
}

/// `trip_to_module`, with what the trip did on the way besides click the
/// path - the menu preferences it set - as well (`nav::go_to_module_noted`).
/// `account` is who the trip is made as (`nav::menu_differs`).
pub async fn trip_to_module_noted<D: Driver>(
    d: &mut D,
    root: &Path,
    route: &Route,
    from: nav::TripFrom,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    who: &str,
    account: Option<&str>,
) -> (ActionOutcome, Vec<String>) {
    // The application's site for a supervised browser's capture, from the
    // route's own start page: a browser signed in by hand never ran the
    // sign-in that would have named it.
    if !route.home.start_url.trim().is_empty() {
        d.set_capture_site(Some(&route.home.start_url));
    }
    let trip = nav::reach_module_noted_stoppable(d, route, from, timing, cancel, who, account);
    let ((mut out, notes), said) = area_learning::collecting(trip).await;
    // A save the module's page sent as it opened fails the case here,
    // before step 1 acts on it.
    if let Some(sentence) = d.take_save_blocked() {
        out = ActionOutcome::failed(sentence);
        out.screenshot = runner::picture(d, root).await;
    } else if !out.ok && !out.harness && !runner::ended_by_stop(&out) {
        out.screenshot = runner::picture(d, root).await;
        // Read after the picture: taking it read every event the page had
        // sent by then - a save among them is the reason.
        match d.take_save_blocked() {
            Some(sentence) => {
                let shot = out.screenshot.take();
                out = ActionOutcome::failed(sentence);
                out.screenshot = shot;
            }
            None => log_the_page(d, who, &mut out),
        }
    }
    // A blocked save replaces the trip's words, not what it had to say of
    // the side or of the account.
    if !out.ok {
        for sentence in said.side.iter().chain(&said.lost) {
            if !out.detail.contains(sentence.as_str()) {
                out.detail = format!("{}. {sentence}", out.detail.trim_end_matches('.'));
            }
        }
    }
    (out, notes)
}

/// How the application log names a case of an unattended run.
fn who(case_id: i32) -> String {
    format!("unattended run, case {case_id}")
}

/// Where each case's fresh browser comes from: for an unattended run, a
/// fresh context in the run's one browser (`one_browser`). The tests give
/// fakes.
pub trait Browsers {
    type D: Driver;
    /// Whether a failed case's video is wanted ("Keep a video of failed
    /// cases"). Read once when the run starts. The tests' fakes say what
    /// the test needs.
    fn keep_failed_video(&self) -> bool {
        crate::app_settings::current().autorun_failed_video
    }
    fn open(&mut self) -> impl std::future::Future<Output = Result<Self::D, String>>;
    fn close(&mut self, d: Self::D) -> impl std::future::Future<Output = ()>;
}

/// The words before the batch number in [`stopped_at_pause`]. The webview
/// says the same (`src/screens/AutoRun/plan.ts`, `STOPPED_AT_PAUSE`).
pub const STOPPED_AT_PAUSE: &str = "not run: the run stopped at a pause before Batch";

/// The reason each case left is recorded with when a run ends at the pause
/// before batch `batch`, and the outcome of each of its steps:
/// `not run: the run stopped at a pause before Batch 2`.
pub fn stopped_at_pause(batch: u32) -> String {
    format!("{STOPPED_AT_PAUSE} {batch}")
}

/// A case left when the run was stopped while the company network was gone.
pub const NETWORK_STOPPED: &str = "the run was stopped while the company network was unreachable";
/// A case left when the network stayed gone for the whole time limit.
pub const NETWORK_GAVE_UP: &str = "the company network was unreachable for 30 minutes";
/// Appended to the reason of a case kept after its network re-runs ran out.
pub const NETWORK_EVERY_TIME: &str = " (the company network was unreachable each time this case ran)";

/// Where an unattended run pauses before a batch: a reset point, settings
/// to set, or both. The command gives one that asks the person in the app
/// (`reset_wait::AppGate`); the tests give one that answers as told.
pub trait ResetGate {
    /// Wait at `reset` until a person answers: `true` carries on with the
    /// next batch, `false` ends the run there. `remaining` is every case
    /// still to run, the next one first. A Stop (`cancel`) while waiting
    /// answers `false`. There is no time limit.
    fn wait(&mut self, reset: &Pause, remaining: &[i32], cancel: &AtomicBool) -> impl std::future::Future<Output = bool>;

    /// Whether the company network answers right now. `Unchecked` (the
    /// default) means there is nothing to check and the run never pauses
    /// for it.
    fn network(&mut self) -> impl std::future::Future<Output = Network> {
        std::future::ready(Network::Unchecked)
    }

    /// Wait until the network answers again, a Stop (`cancel`) or the time
    /// limit; `before_case_id` is the case the run was about to run.
    fn wait_for_network(&mut self, _before_case_id: i32, _cancel: &AtomicBool) -> impl std::future::Future<Output = WaitEnd> {
        std::future::ready(WaitEnd::Resumed)
    }
}

/// A gate for a run with no reset points: it is never asked, and would
/// carry on if it were.
pub struct NeverPauses;

impl ResetGate for NeverPauses {
    async fn wait(&mut self, _reset: &Pause, _remaining: &[i32], _cancel: &AtomicBool) -> bool {
        true
    }
}

pub struct Proposal {
    pub verdict: &'static str,
    pub reason: String,
}

/// One case of a selection, as the frontend knows it before its script is
/// read. `module` is the test case's Module field.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseToRun {
    pub case_id: i32,
    pub title: String,
    pub module: Option<String>,
}

/// Whole milliseconds of a span.
fn ms(d: std::time::Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

fn not_run(step: &StepScript, why: &str) -> StepRecord {
    StepRecord {
        step_number: step.step_number,
        outcomes: step.actions.iter().map(|_| ActionOutcome::failed(why)).collect(),
        screenshot: None,
        downloads: Vec::new(),
        tab: None,
        dialog: None,
        components: Vec::new(), duration_ms: None,
    }
}

pub(crate) fn was_run(o: &ActionOutcome) -> bool {
    !o.detail.starts_with("not run:")
}

/// The runner's sentence for a failed trip to the module, when this failed
/// outcome is one the runner wrote: the "Go to X" line itself, or a
/// `sign_in`'s trip back. Decided by where the outcome sits, never by its
/// words alone - a page's dialog or a script's `check_text` value can say
/// the same thing, and that is still the page failing the test.
fn unreached<'a>(action: Option<&Action>, n: i32, o: &'a ActionOutcome) -> Option<&'a str> {
    if n == MODULE_STEP {
        return Some(o.detail.as_str());
    }
    match action {
        // Another holder had the account: the case was never signed in as
        // it, so the run could not carry it out - Blocked, not Failed.
        Some(Action::SignIn { .. }) if super::lease::is_in_use(&o.detail) => Some(o.detail.as_str()),
        Some(Action::SignIn { .. }) => nav::unreached_after_sign_in(&o.detail),
        // The runner's own refusal (runner.rs, the `Navigate if
        // !direct_urls` arm) is written without going through
        // `execute_in`, so no page dialog is ever appended to it: it is
        // exactly this sentence, for this step.
        Some(Action::Navigate { .. } | Action::OpenTab { .. }) if o.detail == nav::no_address(n) => Some(o.detail.as_str()),
        // The same refusal, met inside a guard: said after what the guard
        // had already done.
        Some(Action::WhenVisible { .. } | Action::WhenHidden { .. }) if o.detail.ends_with(&nav::no_address(n)) => Some(o.detail.as_str()),
        _ => None,
    }
}

/// `signed_in`: None when no account applies to the case, Some(ok) otherwise.
pub fn propose(script: &CaseScript, steps: &[StepRecord], signed_in: Option<bool>, stopped: bool) -> Proposal {
    propose_with(script, steps, signed_in, stopped, &ComponentFile::default())
}

/// [`propose`], with the project's components: an outcome a component ran
/// is read against the action it ran (`components::ran_actions`), so a
/// refusal inside a component is told apart the same way.
pub fn propose_with(
    script: &CaseScript,
    steps: &[StepRecord],
    signed_in: Option<bool>,
    stopped: bool,
    components: &ComponentFile,
) -> Proposal {
    let paired: Vec<(i32, Vec<Ran>)> = steps
        .iter()
        .map(|s| {
            let ran = script
                .steps
                .iter()
                .find(|st| st.step_number == s.step_number)
                .map(|st| ran_actions(&st.actions, &s.outcomes, components, &s.components))
                .unwrap_or_default();
            (s.step_number, ran)
        })
        .collect();
    let action_at = |n: i32, i: usize| {
        paired.iter().find(|(m, _)| *m == n).and_then(|(_, r)| r.get(i)).and_then(|r| r.action.as_ref())
    };
    let ran = || {
        steps
            .iter()
            .flat_map(|s| s.outcomes.iter().enumerate().map(move |(i, o)| (s.step_number, i, o)))
            .filter(|(_, _, o)| was_run(o))
    };
    // A no-save script whose page tried to save failed, wherever that
    // happened - even on the way to the module, which would otherwise read
    // as a run that could not start the case. Only the runner writes this
    // sentence, and only for a no-save script.
    if script.no_save {
        if let Some((n, _, o)) = ran().find(|(_, _, o)| !o.ok && save_guard::is_blocked(&o.detail)) {
            let at = match n {
                SIGN_IN_STEP => "while signing in".to_string(),
                MODULE_STEP => "while going to the module".to_string(),
                _ => format!("step {n}"),
            };
            return Proposal { verdict: "Failed", reason: format!("{at}: {}", o.detail) };
        }
    }
    if let Some((n, _, o)) = ran().find(|(_, _, o)| !o.ok && o.harness) {
        let at = match n {
            SIGN_IN_STEP => "while signing in".to_string(),
            MODULE_STEP => "while going to the module".to_string(),
            _ => format!("at step {n}"),
        };
        return Proposal { verdict: "Blocked", reason: format!("the browser stopped answering {at}: {}", o.detail) };
    }
    // The run could not put the case where its steps begin: that is not
    // the application failing the test.
    if let Some(why) = ran().filter(|(_, _, o)| !o.ok).find_map(|(n, i, o)| unreached(action_at(n, i), n, o)) {
        return Proposal { verdict: "Blocked", reason: why.to_string() };
    }
    if signed_in == Some(false) {
        let why = steps
            .iter()
            .find(|s| s.step_number == SIGN_IN_STEP)
            .and_then(|s| s.outcomes.last())
            .map(|o| o.detail.clone())
            .unwrap_or_default();
        return Proposal { verdict: "Blocked", reason: why };
    }
    if let Some((n, _, o)) = ran().find(|(_, _, o)| !o.ok) {
        let usual = format!("step {n}: {}", o.detail);
        // The case's script says this step's failure is the application's:
        // say so in front of what the page showed.
        let reason = match &script.suspected_defect {
            Some(mark) if mark.step_number == n => format!("{} - {usual}", super::defects::label(mark)),
            _ => usual,
        };
        return Proposal { verdict: "Failed", reason };
    }
    // Any action a Stop left unrun, whether or not the caller noticed it.
    if stopped || steps.iter().flat_map(|s| &s.outcomes).any(runner::ended_by_stop) {
        return Proposal { verdict: "", reason: STOPPED_BEFORE_FINISHED.into() };
    }
    if !script.case_steps().flat_map(|s| &s.actions).any(|a| a.is_check()) {
        return Proposal { verdict: "", reason: "this script checks nothing, so there is nothing to propose".into() };
    }
    Proposal { verdict: "Passed", reason: format!("every action of {} steps passed", script.case_steps().count()) }
}

/// Run one whole case as the script's own account, with no module step.
/// Kept for callers that have no route; `run_case_as` is the full form.
pub async fn run_case<D: Driver>(
    d: &mut D,
    root: &Path,
    organization: &str,
    project: &str,
    script: &CaseScript,
    timing: &Timing,
    cancel: &AtomicBool,
    on_step: &mut (dyn FnMut(i32) + Send),
) -> CaseRecord {
    let mut lease = Held::new(Holder::Case { run: String::new() }, timing.lease_wait());
    let account = script.account.as_deref();
    run_case_as(d, root, organization, project, &mut lease, script, account, None, timing, cancel, false, on_step).await
}

/// Run one whole case: an optional sign-in as `account` (step
/// `SIGN_IN_STEP`), then, with a `route`, the trip to the module
/// (`MODULE_STEP`), then every scripted step in order, stopping the case
/// (but not the run) after the first step that fails or once `cancel` is
/// set.
///
/// The case signs in only once it holds its account in `lease`, which
/// waits for a case or a template run up to `timing`'s lease wait; a case
/// that cannot get it is Blocked with the sentence that says who had it,
/// and never signs in. The caller owns `lease` and lets it go once the
/// case's browser is closed (`one_go`).
///
/// With `record_video` the page is recorded from the start of the case's
/// own work - just before the sign-in (just before the check that a kept
/// browser is still signed in), once the account is held - so the video shows
/// the whole flow, a failed sign-in included, up to the last step. A typed
/// account name can be on it; the password field is masked by the page. The
/// video is kept, as `CaseRecord::video`, only when the case is proposed
/// Failed or Blocked. A recording that cannot start, stop or be read only means no
/// video: it never changes the case's result.
///
/// However the case ends - passed, failed, stopped, or never started -
/// every tab but `main` is closed before this returns: no tab carries over
/// into the next case.
#[allow(clippy::too_many_arguments)]
pub async fn run_case_as<D: Driver>(
    d: &mut D,
    root: &Path,
    organization: &str,
    project: &str,
    lease: &mut Held,
    script: &CaseScript,
    account: Option<&str>,
    route: Option<&Route>,
    timing: &Timing,
    cancel: &AtomicBool,
    record_video: bool,
    on_step: &mut (dyn FnMut(i32) + Send),
) -> CaseRecord {
    run_case_reusing(d, root, organization, project, lease, script, account, route, timing, cancel, record_video, None, on_step).await
}

/// `run_case_as` for a browser the case before left signed in as `account`
/// (`reused` is how long the check that it still was took, in ms): the case
/// does not wait for the account's lease, which the browser already holds,
/// or sign in; its step 0 says so (`kept_browser::reused_detail`).
#[allow(clippy::too_many_arguments)]
pub async fn run_case_reusing<D: Driver>(
    d: &mut D,
    root: &Path,
    organization: &str,
    project: &str,
    lease: &mut Held,
    script: &CaseScript,
    account: Option<&str>,
    route: Option<&Route>,
    timing: &Timing,
    cancel: &AtomicBool,
    record_video: bool,
    reused: Option<u64>,
    on_step: &mut (dyn FnMut(i32) + Send),
) -> CaseRecord {
    run_case_reusing_db(d, root, organization, project, lease, script, account, route, timing, cancel, record_video, reused, &DbSource::default(), None, on_step).await
}

/// `run_case_reusing`, with the database the case's `expect_database` steps
/// ask (`db`): none, as a case run without one, when `run_case_reusing` is
/// called.
#[allow(clippy::too_many_arguments)]
pub async fn run_case_reusing_db<D: Driver>(
    d: &mut D,
    root: &Path,
    organization: &str,
    project: &str,
    lease: &mut Held,
    script: &CaseScript,
    account: Option<&str>,
    route: Option<&Route>,
    timing: &Timing,
    cancel: &AtomicBool,
    record_video: bool,
    reused: Option<u64>,
    db: &DbSource<'_>,
    seeder: Option<&crate::seeder::case::CaseSeeder>,
    on_step: &mut (dyn FnMut(i32) + Send),
) -> CaseRecord {
    let mut cycles = None;
    let case = closed_errors::collecting(Box::pin(run_case_in(d, root, organization, project, lease, script, account, route, timing, cancel, record_video, reused, db, seeder, &mut cycles, on_step)));
    let ((mut record, closed), said) = area_learning::collecting(case).await;
    record.closed_errors = closed;
    record.notice = area_learning::on_notice(record.notice.take(), &said);
    // The performance cycles the case made go while its browser still holds
    // the sign-in, whatever the case's result: the verdict is already made
    // and never changes for what happens here.
    if let Some(cycles) = cycles {
        let lines = crate::seeder::case::finish_boxed(d, cycles).await;
        crate::seeder::case::journal(&mut record, lines);
    }
    d.close_other_tabs().await;
    record
}

/// `run_case_reusing_db`'s future, boxed for `go_once`: the future is made in
/// this frame and moved to the heap before it is left, so the frame that
/// awaits it keeps a pointer, not the case's whole state (in a debug build
/// each await keeps its own copies of what it awaits).
#[allow(clippy::too_many_arguments)]
fn run_case_boxed<'a, D: Driver>(
    d: &'a mut D,
    root: &'a Path,
    organization: &'a str,
    project: &'a str,
    lease: &'a mut Held,
    script: &'a CaseScript,
    account: Option<&'a str>,
    route: Option<&'a Route>,
    timing: &'a Timing,
    cancel: &'a AtomicBool,
    record_video: bool,
    reused: Option<u64>,
    db: &'a DbSource<'a>,
    seeder: Option<&'a crate::seeder::case::CaseSeeder>,
    on_step: &'a mut (dyn FnMut(i32) + Send),
) -> std::pin::Pin<Box<impl std::future::Future<Output = CaseRecord> + 'a>> {
    Box::pin(run_case_reusing_db(d, root, organization, project, lease, script, account, route, timing, cancel, record_video, reused, db, seeder, on_step))
}

/// The sign-in's cookies, taken again after the app's own pages loaded
/// (`replay_to::retake_sign_in`), so the next case's check of a kept browser
/// compares against what the browser holds now. A recipe that cannot be read
/// leaves the print as it was.
async fn retake_print<D: Driver>(d: &mut D, root: &Path, organization: &str, project: &str, lease: &mut Held, by: &str) {
    if let Ok(recipe) = recipe::load_effective_recipe(root, organization, project) {
        let _ = super::replay_to::retake_sign_in(d, &recipe.origins(), lease, by).await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_case_in<D: Driver>(
    d: &mut D,
    root: &Path,
    organization: &str,
    project: &str,
    lease: &mut Held,
    script: &CaseScript,
    account: Option<&str>,
    route: Option<&Route>,
    timing: &Timing,
    cancel: &AtomicBool,
    record_video: bool,
    reused: Option<u64>,
    db: &DbSource<'_>,
    seeder: Option<&crate::seeder::case::CaseSeeder>,
    cycles: &mut Option<Box<crate::seeder::case::CaseCleanup>>,
    on_step: &mut (dyn FnMut(i32) + Send),
) -> CaseRecord {
    let began = Instant::now();
    let mut steps: Vec<StepRecord> = Vec::with_capacity(script.steps.len() + 2);
    let mut signed_in = None;
    let mut current = None;
    let mut stopped = false;
    let (mut sign_in_took, mut area_took) = (0u64, 0u64);

    // Why the rest of the case is not being run, once something decided
    // that. Checked here too, before the sign-in - a stop asked for while
    // this case was still only "opening" must leave it completely
    // untouched, not just cut short after already having signed in.
    let mut skip: Option<&'static str> = if cancel.load(Ordering::SeqCst) {
        stopped = true;
        Some(AFTER_STOP)
    } else {
        None
    };

    // A case with an open data or wording divergence (or one waiting for
    // its repair) never runs: it is Blocked with the sentence, before it
    // signs in, and so never counts as passed.
    if skip.is_none() {
        if let Some(why) = super::divergences::needs_ruling(root, organization, project, script.case_id) {
            let mut record = blocked_before_start(script, account, why);
            record.duration_ms = i32::try_from(began.elapsed().as_millis()).ok();
            return record;
        }
    }

    // A no-save script never runs unguarded: the guard goes on before
    // anything happens in the browser, or the case does not run at all.
    if skip.is_none() && script.no_save {
        let words = nav::load_nav(root, organization, project).map(|n| n.save_words);
        let guarded = match words {
            Err(why) => Err(why),
            Ok(words) => d.guard_saves(&words).await.map_err(|e| e.to_string()),
        };
        if let Err(why) = guarded {
            let mut record = blocked_before_start(script, account, save_guard::setup_failed(&why));
            record.duration_ms = i32::try_from(began.elapsed().as_millis()).ok();
            return record;
        }
    }

    if skip.is_none() {
        if let Some(key) = account {
            on_step(SIGN_IN_STEP);
            // The account is this case's from before its sign-in to its
            // end, whichever way the sign-in goes: one that fails partway
            // may still have signed the account in.
            // A Stop pressed while the case waits for its account ends the
            // wait; one that lands as the account comes free still stops
            // the case before it signs in.
            // A reused browser already holds it.
            let held = if reused.is_some() {
                Some(Ok(()))
            } else {
                tokio::select! {
                    held = lease.hold(root, key) => Some(held),
                    () = stop_asked(cancel) => None,
                }
            };
            match held {
                Some(Ok(())) if !cancel.load(Ordering::SeqCst) => {}
                Some(Err(why)) if !cancel.load(Ordering::SeqCst) => {
                    let mut record = blocked_before_start(script, account, why);
                    record.duration_ms = i32::try_from(began.elapsed().as_millis()).ok();
                    return record;
                }
                _ => {
                    stopped = true;
                    skip = Some(AFTER_STOP);
                }
            }
        }
    }
    // The video of the case, when one is wanted and the case will begin: it
    // starts here - the lease is held and nothing before this decided to skip
    // the case - so it shows the whole flow, from the sign-in (or, in a
    // reused browser, the check that it still is signed in) through the trip
    // to the module to the last step. A case blocked or stopped before this
    // point is never recorded.
    let recording = match (record_video, skip) {
        (true, None) => recording::start(d, &who(script.case_id)).await,
        _ => None,
    };
    // The recording's start, and where each step began on it: one clock read
    // per step, reusing the instants the steps already take.
    let clock = recording.as_ref().map(|r| r.started());
    let mut video_steps: Vec<super::VideoStep> = Vec::new();
    if skip.is_none() {
        if let (Some(_), Some(check_ms)) = (account, reused) {
            // Signed in already, by the case before: no sign-in, and the
            // trip below goes from where the browser stands.
            sign_in_took = check_ms;
            let out = ActionOutcome::passed(super::kept_browser::reused_detail(check_ms));
            steps.push(StepRecord { step_number: SIGN_IN_STEP, outcomes: vec![out], screenshot: None, downloads: Vec::new(), tab: None, dialog: None, components: Vec::new(), duration_ms: Some(check_ms) });
            if clock.is_some() {
                video_steps.push(super::VideoStep { step_number: SIGN_IN_STEP, cleanup: false, at_ms: 0, failed: false, actions: Vec::new() });
            }
        } else if let Some(key) = account {
            let signing_in = Instant::now();
            let out = match signin::prepare(root, organization, project, key) {
                Err(why) => vec![ActionOutcome::failed(why)],
                Ok((recipe, who)) => {
                    let signed = signin::sign_in_in_stoppable(d, root, &recipe, &who, timing, &lease.browser_words(), Some(cancel)).await;
                    let mut all = signed.steps.clone();
                    all.push(as_action_outcome(&signed));
                    all
                }
            };
            let ok = out.last().is_some_and(|o| o.ok);
            signed_in = Some(ok);
            sign_in_took = ms(signing_in.elapsed());
            // What the sign-in left in the browser, for the next case to
            // check a kept browser against.
            if ok {
                retake_print(d, root, organization, project, lease, "the case's sign-in").await;
            }
            steps.push(StepRecord { step_number: SIGN_IN_STEP, outcomes: out, screenshot: None, downloads: Vec::new(), tab: None, dialog: None, components: Vec::new(), duration_ms: Some(sign_in_took) });
            if let Some(c) = clock {
                video_steps.push(super::VideoStep { step_number: SIGN_IN_STEP, cleanup: false, at_ms: video_marks::offset_ms(c, signing_in), failed: false, actions: Vec::new() });
            }
        }
        skip = (signed_in == Some(false)).then_some(AFTER_FAILED_SIGN_IN);
        if signed_in == Some(false)
            && steps.last().is_some_and(|s| s.outcomes.iter().any(|o| o.detail.contains(signin::SIGN_IN_STOPPED)))
        {
            skip = Some(AFTER_STOP);
            stopped = true;
        }
    }

    // A script that cleans up performance cycles gets its tag here, signed
    // in and before the trip to the module, so no step can make a cycle the
    // seeder could not delete afterwards. A seeder that is not there Blocks
    // the case: the runner's own line before step 1.
    let mut filled: Option<Box<CaseScript>> = None;
    if skip.is_none() && !script.cleanup.is_empty() {
        match crate::seeder::case::start_boxed(d, seeder, script, cancel).await {
            crate::seeder::case::Start::Stopped => {
                skip = Some(AFTER_STOP);
                stopped = true;
            }
            crate::seeder::case::Start::Blocked(line) => {
                let locked = line.outcomes.first().is_some_and(|o| o.detail == crate::seeder::case::NOT_ON_THIS_MACHINE);
                skip = Some(if locked { AFTER_NEEDS_MODULE } else { AFTER_SEEDER_NOT_READY });
                steps.push(*line);
            }
            crate::seeder::case::Start::Ready(prepared) => {
                let crate::seeder::case::Prepared { script: copy, cleanup, .. } = *prepared;
                *cycles = Some(cleanup);
                filled = Some(Box::new(copy));
            }
        }
    }
    let script: &CaseScript = filled.as_deref().unwrap_or(script);

    if let (None, Some(r)) = (skip, route) {
        if cancel.load(Ordering::SeqCst) {
            skip = Some(AFTER_STOP);
            stopped = true;
        } else {
            on_step(MODULE_STEP);
            // The case's own sign-in just above, when it had one; otherwise
            // the browser comes as it was left.
            let from = if signed_in == Some(true) { nav::TripFrom::SignIn } else { nav::TripFrom::Elsewhere };
            let reaching = Instant::now();
            let out = trip_to_module_noted(d, root, r, from, timing, Some(cancel), &who(script.case_id), account).await.0;
            area_took = ms(reaching.elapsed());
            // The app's own pages on the way may have re-issued the
            // sign-in's cookies.
            if out.ok && (signed_in == Some(true) || reused.is_some()) {
                retake_print(d, root, organization, project, lease, "the trip to the module").await;
            }
            if save_guard::is_blocked(&out.detail) {
                skip = Some(AFTER_FAILED_STEP);
            } else if runner::ended_by_stop(&out) {
                skip = Some(AFTER_STOP);
                stopped = true;
            } else if !out.ok {
                skip = Some(AFTER_UNREACHED);
            }
            steps.push(StepRecord {
                step_number: MODULE_STEP,
                outcomes: vec![out],
                screenshot: None,
                downloads: Vec::new(),
                tab: None,
                dialog: None,
                components: Vec::new(), duration_ms: Some(area_took),
            });
            if let Some(c) = clock {
                video_steps.push(super::VideoStep { step_number: MODULE_STEP, cleanup: false, at_ms: video_marks::offset_ms(c, reaching), failed: false, actions: Vec::new() });
            }
        }
    }

    // Where each step that ran began, by its index in `steps`: the files
    // the browser saved are put on the step they started in once the case
    // is over, so one still arriving as its step ended is not left out.
    let mut step_began: Vec<(usize, Instant)> = Vec::new();
    // The other areas the script's `return_to_area` actions name, read once
    // before step 1, as the case's own route was.
    let names = runner::named_areas(script.steps.iter().flat_map(|s| s.actions.iter()));
    let areas = runner::area_routes(root, organization, project, &names);
    // The recipe and the areas file each step looks at: read once for the
    // case, and again only when one changed.
    let files = super::run_files::RunFiles::default();
    // What the page met before step 1 - the sign-in, the trip to the
    // module - is no step's error.
    super::page_errors::drop_all(d);
    let mut page_errors_seen = 0u32;
    // Each step's picture, by its index in `steps`, still being taken or
    // written. At most one is still being taken: the latest, which the next
    // step settles before it changes the page, or before its own picture
    // is asked for. Every one is finished before the record is made.
    let mut pictures: Vec<(usize, runner::Picture)> = Vec::new();
    // The case's last action that changed the page, carried from step to
    // step: a failure names what the page answered the step before.
    let mut noted = runner::Noted::default();
    noted.in_case(script.area.as_deref());
    let stepping = Instant::now();
    // Whether a step of the case itself began, and whether the browser
    // stopped answering in one: the clean-up runs only after the first and
    // never after the second.
    let (mut began_steps, mut gone) = (false, false);
    // Where the clean-up's record is in `steps`, once it is there: taken
    // out once every picture and download is on it.
    let mut cleanup_at: Option<usize> = None;
    let order: Vec<&StepScript> = script.in_run_order().collect();
    for (at, step) in order.iter().copied().enumerate() {
        if step.cleanup {
            cleanup_at = Some(steps.len());
        } else if skip.is_none() && cancel.load(Ordering::SeqCst) {
            skip = Some(AFTER_STOP);
            stopped = true;
        }
        let why_not = if step.cleanup { cleanup_skip(skip, began_steps, gone, cancel) } else { skip };
        if let Some(why) = why_not {
            steps.push(not_run(step, why));
            continue;
        }
        began_steps |= !step.cleanup;
        on_step(step.step_number);
        let asked_at = Instant::now();
        // A bare `return_to_area` goes where the run went before step 1; one
        // that names an area, to that area.
        let area = match route {
            Some(r) => runner::AreaRoute::To(r),
            None => runner::AreaRoute::Unknown(runner::NO_AREA_IN_RUN),
        };
        // The step's record will be the case's next.
        noted.step = steps.len();
        let mut in_run = runner::InRun {
            db: db.clone(),
            cancel: Some(cancel),
            areas: Some(&areas),
            files: Some(&files),
            fail_on_unexpected_dialog: script.fail_on_unexpected_dialog,
            page_errors: script.page_errors,
            ignore_page_errors: script.ignore_page_errors.clone(),
            picture: pictures.last_mut().map(|(_, p)| p),
            noted: Some(&mut noted),
            next_step_first: order.get(at + 1).filter(|n| !n.cleanup).and_then(|n| n.actions.first()),
            clock,
            ..Default::default()
        };
        let outcomes = match runner::run_step_in_run(
            d,
            root,
            organization,
            project,
            step,
            timing,
            &mut current,
            lease,
            route,
            area,
            &mut in_run,
        )
        .await
        {
            Ok(o) => o,
            Err(why) => step.actions.iter().map(|_| ActionOutcome::failed(why.clone())).collect(),
        };
        // A guard of the step that fired and worked has proved its `then`
        // targets were there: filed as seen in the case's area.
        crate::ai_bridge::file_guard_finds(d, root, organization, project, script.area.clone(), &step.actions, &outcomes).await;
        crate::ai_bridge::forget_fired_guards(root, organization, project, script, step, &outcomes);
        // A save the step before's picture was taken through: that step's.
        let mut late_save = in_run.picture.take().and_then(|p| p.late_save.take());
        let (tab, dialog, components, seen_errors, marks) =
            (in_run.tab, in_run.dialog, in_run.components, in_run.page_errors_seen, in_run.marks);
        if let Some(c) = clock {
            video_steps.push(super::VideoStep {
                step_number: step.step_number,
                cleanup: step.cleanup,
                at_ms: video_marks::offset_ms(c, asked_at),
                failed: false,
                actions: marks,
            });
        }
        // The step's own start, the one its `expect_download` used.
        step_began.push((steps.len(), in_run.began.unwrap_or(asked_at)));
        // One picture still being taken at a time: the step before's is
        // read now, if this step did not change the page.
        if let Some((_, p)) = pictures.last_mut() {
            p.settle(d).await;
            late_save = late_save.or_else(|| p.late_save.take());
        }
        if let (Some(sentence), Some(&(at, _))) = (late_save, pictures.last()) {
            charge_late_save(&mut steps[at], sentence);
            skip = Some(AFTER_FAILED_STEP);
        }
        let mut outcomes = outcomes;
        // A Stop that ended a wait inside the step: the case stops here, as
        // it would have before the next step, with no picture to wait for.
        let stopped_inside = outcomes.iter().any(|o| runner::ended_by_stop(o));
        let harness = outcomes.iter().any(|o| !o.ok && o.harness);
        let picture = if harness || stopped_inside { None } else { Some(runner::step_picture(d, root).await) };
        // A save the page sent after the step's last action had already
        // passed (read as the picture was asked for) is still this step's.
        if let Some(sentence) = d.take_save_blocked() {
            charge_save(&mut outcomes, sentence);
        }
        gone |= harness;
        if stopped_inside {
            // A stop inside the clean-up leaves the case's own steps as
            // they finished.
            stopped |= !step.cleanup;
            skip = Some(AFTER_STOP);
        } else if outcomes.iter().any(|o| !o.ok) {
            skip = Some(AFTER_FAILED_STEP);
        }
        // What the page answered an earlier step's action after it ended.
        let late = noted.take_late();
        // A step that failed teaches the application's rules, under the
        // area the case is in: once per case, as the case stops there. The
        // earlier action its failure line names is learned from whole.
        if outcomes.iter().any(|o| !o.ok) {
            let answers = noted.with_earlier(&late);
            runner::remember_failed_step(root, organization, project, step, &outcomes, &answers, noted.area(), script.case_id);
        }
        runner::credit_late(&mut steps, late);
        steps.push(StepRecord { step_number: step.step_number, outcomes, screenshot: None, downloads: Vec::new(), tab, dialog, components, duration_ms: Some(ms(asked_at.elapsed())) });
        // Page errors the clean-up met are not the case's.
        if !step.cleanup {
            page_errors_seen += seen_errors;
        }
        if let Some(p) = picture {
            pictures.push((steps.len() - 1, p));
        }
    }
    noted.forget(d);
    // Every picture on disk, or none, before the record names it. A
    // browser that went away leaves its step with none.
    // A save read as the last one was taken is its step's.
    for (at, p) in pictures {
        let (file, late_save) = p.finish(d).await;
        steps[at].screenshot = file;
        if let Some(sentence) = late_save {
            charge_late_save(&mut steps[at], sentence);
        }
    }

    // The recording stops with the steps; its video is read only once the
    // case's proposal says it is wanted. A browser that stopped answering is
    // not asked.
    // Read just before the stop, so the length is the video's, less what the
    // browser may cut.
    let length_ms = clock.map(|c| video_marks::offset_ms(c, Instant::now()));
    let stopped_video = match recording {
        Some(r) if !gone => recording::stop(d, r, &who(script.case_id)).await,
        _ => None,
    };

    // The case's one wait for a download still arriving (`one_go` does not
    // wait again), then each file is put on the step it started in.
    let took = began.elapsed();
    let steps_took = ms(stepping.elapsed());
    settle_downloads(d, cancel).await;
    if !step_began.is_empty() {
        // Every tab's: a step's file is the step's whichever tab saved it.
        let all = d.all_downloads();
        for (i, &(at, from)) in step_began.iter().enumerate() {
            let until = step_began.get(i + 1).map(|&(_, next)| next);
            steps[at].downloads = runner::saved_between(&all, from, until);
        }
    }

    // The clean-up is no step of the case: kept apart, so nothing judges
    // or sends it as one.
    let cleanup = cleanup_at.map(|at| steps.remove(at));

    // A file that does not read leaves a component's outcomes unpaired.
    let components = super::components::load_components(root, organization, project).unwrap_or_default();
    let p = propose_with(script, &steps, signed_in, stopped, &components);
    let video = match stopped_video {
        Some(v) if matches!(p.verdict, "Failed" | "Blocked") => recording::keep(d, v, root, &who(script.case_id)).await,
        Some(v) => {
            recording::discard(d, v).await;
            None
        }
        None => None,
    };
    let mut record = CaseRecord { video: None, video_marks: None,
        bugs: vec![],
        case_id: script.case_id,
        title: script.title.clone(),
        verdict: String::new(),
        note: String::new(),
        steps,
        proposed: p.verdict.to_string(),
        reason: p.reason,
        duration_ms: i32::try_from(took.as_millis()).ok(),
        account: account.map(str::to_string),
        retried: None,
        notice: None,
        built: Vec::new(),
        not_listed: Vec::new(),
        closed_errors: Default::default(),
        product_bugs: Vec::new(),
        page_errors_seen,
        phases: Some(CasePhases { sign_in_ms: sign_in_took, area_ms: area_took, steps_ms: steps_took, total_ms: ms(took), ..Default::default() }),
        cleanup,
    };
    record.video = video;
    if let (Some(_), Some(length_ms)) = (&record.video, length_ms) {
        let mut marks = super::VideoMarks { length_ms, steps: video_steps };
        video_marks::mark_failures(&mut marks, &record.steps, record.cleanup.as_ref());
        record.video_marks = Some(marks);
    }
    // A case that passed and whose clean-up failed says both.
    if record.proposed == "Passed" && record.cleanup_line().is_some() {
        record.reason = format!("{}{CLEANUP_FAILED}", record.reason);
    }
    record
}

/// Said after a passed case's reason when its clean-up failed.
pub const CLEANUP_FAILED: &str = ", but its clean-up failed";

/// Why the clean-up step does not run, or `None` when it does: it runs
/// after the case's last step and after a step that failed, once a step
/// of the case began - never once the run was stopped, the case could not
/// start, or the browser stopped answering.
fn cleanup_skip(skip: Option<&'static str>, began_steps: bool, gone: bool, cancel: &AtomicBool) -> Option<&'static str> {
    if cancel.load(Ordering::SeqCst) {
        return Some(AFTER_STOP);
    }
    match skip {
        Some(why) if why == AFTER_FAILED_STEP && began_steps && !gone => None,
        other => other,
    }
}

/// A save the guard stopped while a step's picture was being taken fails
/// that step's last outcome, when nothing else of it failed: the same rule
/// as a save read just after its last action.
fn charge_late_save(step: &mut StepRecord, sentence: String) {
    charge_save(&mut step.outcomes, sentence);
}

/// A save charged to a step fails its last outcome, when nothing else of it
/// failed. A step with no actions (a manual one) has no outcome to fail, so
/// the save is recorded as one, as a page error is: otherwise it is lost and
/// the case could pass.
fn charge_save(outcomes: &mut Vec<ActionOutcome>, sentence: String) {
    if !outcomes.iter().all(|o| o.ok) {
        return;
    }
    match outcomes.last_mut() {
        Some(last) => *last = ActionOutcome::failed(sentence),
        None => outcomes.push(ActionOutcome::failed(sentence)),
    }
}

/// Returns once `cancel` is set, looking every `STOP_POLL`.
async fn stop_asked(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(STOP_POLL).await;
    }
}

/// How often a case waiting for its account looks for a Stop.
const STOP_POLL: std::time::Duration = std::time::Duration::from_millis(50);

fn unrun(case_id: i32, title: &str, proposed: &str, reason: String) -> CaseRecord {
    CaseRecord { video: None, video_marks: None,
        bugs: vec![],
        case_id,
        title: title.to_string(),
        verdict: String::new(),
        note: String::new(),
        steps: vec![],
        proposed: proposed.to_string(),
        reason,
        duration_ms: None,
        account: None,
        retried: None,
        notice: None,
        built: Vec::new(),
        not_listed: Vec::new(),
        closed_errors: Default::default(),
        product_bugs: Vec::new(),
        page_errors_seen: 0, phases: None, cleanup: None,
    }
}

/// A case left when the run ended at the pause before batch `batch`: not
/// run, nothing proposed, and each step of its script (when it has one) not
/// run for the same reason.
fn stopped_at_reset(root: &Path, case: &CaseToRun, batch: u32) -> CaseRecord {
    left_unrun(root, case, stopped_at_pause(batch), stopped_at_pause(batch))
}

/// A case left when the run ended early: not run, nothing proposed, `reason`
/// on the record and `step_why` on each step of its script (when it has one).
fn left_unrun(root: &Path, case: &CaseToRun, reason: String, step_why: String) -> CaseRecord {
    let mut record = unrun(case.case_id, &case.title, "", reason);
    if let Ok(Some(script)) = store::load_script(root, case.case_id) {
        record.steps = script.case_steps().map(|s| not_run(s, &step_why)).collect();
        record.cleanup = script.cleanup_step().map(|s| not_run(s, &step_why));
    }
    record
}

/// One wait for the network, kept in `run.network_pauses`.
async fn pause_for_network<G: ResetGate>(
    gate: &mut G,
    run: &mut LocalRun,
    before_case_id: i32,
    cancel: &AtomicBool,
) -> WaitEnd {
    crate::applog::info(format!("Auto-run unattended: the company network is unreachable before case {before_case_id}; waiting"));
    let paused = Instant::now();
    let mut end = gate.wait_for_network(before_case_id, cancel).await;
    if end == WaitEnd::Resumed && cancel.load(Ordering::SeqCst) {
        end = WaitEnd::Stopped;
    }
    let waited_ms = u32::try_from(paused.elapsed().as_millis()).unwrap_or(u32::MAX);
    run.network_pauses.push(NetworkPauseRecord { before_case_id, waited_ms, outcome: end.outcome().to_string() });
    crate::applog::info(format!("Auto-run unattended: the wait before case {before_case_id} ended: {} after {waited_ms} ms", end.outcome()));
    end
}

/// Why a wait that did not resume ended the run; `None` when it resumed.
fn network_end_reason(end: WaitEnd) -> Option<&'static str> {
    match end {
        WaitEnd::Resumed => None,
        WaitEnd::Stopped => Some(NETWORK_STOPPED),
        WaitEnd::GaveUp => Some(NETWORK_GAVE_UP),
    }
}

/// Record cases `from..` as not run for `why` (the network wait ended the
/// run), tell the screen each is done and save the run. A failed save comes
/// back for the run to report once it has finished.
fn leave_for_network(
    root: &Path,
    cases: &[CaseToRun],
    from: usize,
    why: &str,
    run: &mut LocalRun,
    total: u32,
    built: Built,
    closed: closed_errors::ClosedErrors,
    said: &area_learning::Said,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
) -> Option<String> {
    let run_id = run.id.clone();
    for (k, rest) in cases.iter().enumerate().skip(from) {
        let mut record = left_unrun(root, rest, why.to_string(), format!("not run: {why}"));
        // What was already built, and closed, for the case the run stopped on.
        if k == from {
            record.built = built.names();
            record.not_listed = built.not_listed();
            record.closed_errors = closed.clone();
            record.notice = area_learning::on_notice(record.notice.take(), said);
        }
        let count = record.steps.len() as u32;
        run.cases.push(record);
        progress(tell(&run_id, k as u32, total, rest.case_id, &rest.title, "done", 0, count, ""));
    }
    store::save_run(root, run).err()
}

/// A case that cannot start (design §5): every step shown as not run, the
/// verdict proposed is Blocked, and no browser was opened for it.
fn blocked_before_start(script: &CaseScript, account: Option<&str>, reason: String) -> CaseRecord {
    let why = format!("not run: {reason}");
    CaseRecord { video: None, video_marks: None,
        bugs: vec![],
        case_id: script.case_id,
        title: script.title.clone(),
        verdict: String::new(),
        note: String::new(),
        steps: script.case_steps().map(|s| not_run(s, &why)).collect(),
        proposed: "Blocked".to_string(),
        reason,
        duration_ms: None,
        account: account.map(str::to_string),
        retried: None,
        notice: None,
        built: Vec::new(),
        not_listed: Vec::new(),
        closed_errors: Default::default(),
        product_bugs: Vec::new(),
        page_errors_seen: 0, phases: None, cleanup: script.cleanup_step().map(|s| not_run(s, &why)),
    }
}

/// A case stopped while its data was prepared, before it began: every step
/// not run and nothing proposed, as a case stopped before it finished.
fn stopped_before_start(script: &CaseScript, account: Option<&str>) -> CaseRecord {
    let mut record = blocked_before_start(script, account, STOPPED_BEFORE_FINISHED.to_string());
    record.proposed = String::new();
    record.steps = script.case_steps().map(|s| not_run(s, AFTER_STOP)).collect();
    record.cleanup = script.cleanup_step().map(|s| not_run(s, AFTER_STOP));
    record
}

/// A record of a case Blocked before it began: no step of it ran and it has
/// no sign-in step, so it touched no page.
fn blocked_before_it_began(rec: &CaseRecord) -> bool {
    rec.proposed == "Blocked"
        && rec.reason != STOPPED_BEFORE_FINISHED
        && rec.steps.iter().all(|s| s.step_number != SIGN_IN_STEP && s.outcomes.iter().all(|o| !was_run(o)))
        && rec.cleanup.as_ref().is_none_or(|c| c.outcomes.iter().all(|o| !was_run(o)))
}

/// One `ReplayProgress`, built from plain values rather than a closure so
/// it never has to borrow `run` or `progress` - both are busy elsewhere in
/// the loop this is called from.
#[allow(clippy::too_many_arguments)]
fn tell(
    run_id: &str,
    index: u32,
    total: u32,
    case_id: i32,
    title: &str,
    phase: &str,
    step_number: i32,
    steps: u32,
    proposed: &str,
) -> ReplayProgress {
    ReplayProgress {
        run_id: run_id.to_string(),
        index,
        total,
        case_id,
        title: title.to_string(),
        phase: phase.to_string(),
        step_number,
        steps,
        proposed: proposed.to_string(),
    }
}

/// Where a case sits in the run, for its progress events.
struct Place<'a> {
    run_id: &'a str,
    index: u32,
    total: u32,
    case_id: i32,
    title: &'a str,
    count: u32,
}

/// Whether this run records a video of each case, settled once: wanted by
/// the setting, then (by the first browser opened) possible. A browser found
/// unable to record is said once on the run (`LocalRun::video_unavailable`).
struct VideoPlan {
    wanted: bool,
    /// 0 not asked yet, 1 can record, 2 cannot.
    supported: std::sync::atomic::AtomicU8,
}

impl VideoPlan {
    fn new(wanted: bool) -> VideoPlan {
        VideoPlan { wanted, supported: std::sync::atomic::AtomicU8::new(0) }
    }

    /// Whether to record the case that has this browser. The first browser
    /// is asked what it can do; the answer holds for the run.
    async fn decide<D: Driver>(&self, d: &mut D, case_id: i32) -> bool {
        if !self.wanted {
            return false;
        }
        match self.supported.load(Ordering::SeqCst) {
            1 => return true,
            2 => return false,
            _ => {}
        }
        let support = recording::support(d).await;
        if let recording::Support::No(why) = &support {
            crate::applog::info(format!("{}: no video of failed cases: {why}", who(case_id)));
        }
        self.supported.store(if support.is_yes() { 1 } else { 2 }, Ordering::SeqCst);
        support.is_yes()
    }

    /// The browser was found unable to record.
    fn found_unable(&self) -> bool {
        self.supported.load(Ordering::SeqCst) == 2
    }
}

/// Let go of the video a record that is not kept wrote: a case run again
/// (the network came back) or a run that ends at a network wait.
fn drop_video(root: &Path, record: &CaseRecord) {
    if let Some(v) = record.video.as_deref() {
        store::discard_video(root, v);
    }
}

/// What one go at a case needs.
#[derive(Clone, Copy)]
struct Go<'a> {
    video: &'a VideoPlan,
    root: &'a Path,
    organization: &'a str,
    project: &'a str,
    script: &'a CaseScript,
    /// The case's records and the run's memory, for a try that prepares
    /// its fixtures again.
    data: &'a setup::CaseData<'a>,
    account: Option<&'a str>,
    route: Option<&'a Route>,
    timing: &'a Timing,
    cancel: &'a AtomicBool,
    /// Where the case's `expect_database` steps are asked.
    db: &'a DbSource<'a>,
}

/// How long a case's browser stays open, once its steps are done, for a
/// download still on its way.
const DOWNLOAD_SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// A download the last step started may still be arriving as the case
/// ends. Its browser is kept a little while it does, so the file is kept
/// under its own name rather than left half written under its guid. A case
/// with nothing in progress closes at once, and a Stop ends the wait within
/// `STOP_POLL`.
pub async fn settle_downloads<D: Driver>(d: &mut D, cancel: &AtomicBool) {
    use crate::browser::downloads::DownloadState;
    let until = Instant::now() + DOWNLOAD_SETTLE;
    while !cancel.load(Ordering::SeqCst)
        && Instant::now() < until
        && d.all_downloads().iter().any(|e| e.state == DownloadState::InProgress)
    {
        d.idle(STOP_POLL).await;
    }
}

/// One go at a case: in the browser the case before kept (`reuse`, when it
/// still stands signed in as the case's account), otherwise in a fresh one.
/// The browser is given back, or - when `may_keep` holds for how the case
/// ended - left in `kept` with the account's lease for the next case. `Err`
/// is why the browser did not open: the case never ran, so the caller
/// decides what record that leaves. A case that did not pass in a reused
/// browser goes once more in a fresh one, and that record is the case's.
async fn one_go<B: Browsers>(
    browsers: &mut B,
    go: &Go<'_>,
    saved: &CaseScript,
    at: &Place<'_>,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
    kept: &mut Option<KeptBrowser<B::D>>,
    reuse: bool,
    built: &mut Built,
) -> Result<CaseRecord, String> {
    let (first, reused) = Box::pin(go_once(browsers, go, at, progress, kept, reuse)).await?;
    let again = reused && matches!(first.proposed.as_str(), "Failed" | "Blocked") && !go.cancel.load(Ordering::SeqCst);
    if !again {
        return Ok(first);
    }
    crate::applog::info(format!("{}: the case did not pass in the browser the case before kept, so it goes again in a fresh one", who(at.case_id)));
    // A case with a setup runs it again first, in a browser of its own: the
    // first go may have changed the draft it made. A setup that cannot run
    // leaves the first record as it is, as the transient retry does.
    let rerun;
    let go = if saved.setup.is_some() {
        close_kept(browsers, kept).await;
        match setup::prepare_case(browsers, go.root, go.organization, go.project, saved, go.data, go.timing, go.cancel).await {
            Ok(prepared) => {
                built.add_fixtures(&prepared.built);
                built.add_not_listed(&prepared.not_listed);
                rerun = prepared.script;
                Go { script: &rerun, ..*go }
            }
            Err(not) => {
                built.add_fixtures(&not.built);
                built.add_not_listed(&not.not_listed);
                return Ok(transient::retry_not_started(first, &not.why));
            }
        }
    } else {
        *go
    };
    let go = &go;
    match Box::pin(go_once(browsers, go, at, progress, kept, false)).await {
        Ok((second, _)) => {
            // The first go's video is of a try that is no longer the record.
            drop_video(go.root, &first);
            Ok(second)
        }
        // No fresh go to keep: the first record stands.
        Err(_) => Ok(first),
    }
}

/// `one_go`'s one try (boxed by its caller: a whole case's state is too
/// much to keep on the run loop's stack). The bool is whether a kept browser
/// was reused and the case is to go again in a fresh one if it does not pass:
/// false for a case Blocked before it began.
async fn go_once<B: Browsers>(
    browsers: &mut B,
    go: &Go<'_>,
    at: &Place<'_>,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
    kept: &mut Option<KeptBrowser<B::D>>,
    reuse: bool,
) -> Result<(CaseRecord, bool), String> {
    let (run_id, index, total, case_id, title, count) = (at.run_id, at.index, at.total, at.case_id, at.title, at.count);
    progress(tell(run_id, index, total, case_id, title, "opening", 0, count, ""));
    let opening = Instant::now();
    // The browser the case before kept, when it still stands signed in.
    let mut again: Option<(B::D, Held, u64, kept_browser::Ended)> = None;
    match (reuse, go.account, kept.take()) {
        (true, Some(key), Some(KeptBrowser { mut driver, lease, ended: before })) => {
            let checking = Instant::now();
            match super::replay_to::signed_in_here_why(&mut driver, go.root, go.organization, go.project, key, &Some(key.to_string()), &lease, go.timing).await {
                Ok(()) => again = Some((driver, lease, ms(checking.elapsed()), before)),
                Err(why) => {
                    crate::applog::info(format!("{}: the browser the case before kept is not reused: {}", who(case_id), why.reason()));
                    browsers.close(driver).await;
                    drop(lease);
                }
            }
        }
        // Not wanted: never two signed-in browsers.
        (_, _, mut other) => close_kept(browsers, &mut other).await,
    }
    let was_reused = again.is_some();
    let mut opening_fresh = opening;
    let (mut d, mut lease, check_ms, before) = match again {
        Some((d, lease, check_ms, before)) => (d, lease, Some(check_ms), Some(before)),
        None => match { opening_fresh = Instant::now(); browsers.open().await } {
            Err(why) => return Err(why),
            // The case's account, held until its browser is closed: a local
            // here, so an end, a stop (this future dropped) and a panic all
            // let it go too.
            Ok(d) => (d, Held::new(Holder::Case { run: run_id.to_string() }, go.timing.lease_wait()), None, None),
        },
    };
    let open_ms = if was_reused { 0 } else { ms(opening_fresh.elapsed()) };
    // The case's downloads are kept with the run. A browser that
    // will not save them still runs the case: a step that checks a
    // download then says none came.
    if let Err(e) = d.enable_downloads(&store::downloads_dir(go.root, run_id)).await {
        crate::applog::warn(format!("{}: downloads could not be switched on: {e}", who(case_id)));
    }
    // The clean-up is no step of the case: its own phase.
    let tidy = go.script.cleanup_step().map(|s| s.step_number);
    let mut on_step = |n: i32| {
        let phase = match n {
            SIGN_IN_STEP => "signing_in",
            MODULE_STEP => "module",
            _ if Some(n) == tidy => "cleanup",
            _ => "step",
        };
        progress(tell(run_id, index, total, case_id, title, phase, n, count, ""));
    };
    let record_video = go.video.decide(&mut d, case_id).await;
    // Only a script that opted in looks for a seeder: the others read nothing.
    let cycles_of = (!go.script.cleanup.is_empty()).then(|| crate::seeder::case::seeder_for_case(run_id, case_id)).flatten();
    let mut rec = run_case_boxed(
        &mut d,
        go.root,
        go.organization,
        go.project,
        &mut lease,
        go.script,
        go.account,
        go.route,
        go.timing,
        go.cancel,
        record_video,
        check_ms,
        go.db,
        cycles_of.as_deref(),
        &mut on_step,
    )
    .await;
    // A case Blocked before it began (a divergence waiting for a ruling, a
    // no-save guard that would not go on) touched no page: in a reused
    // browser that is not the browser's fault, so it stays as it was for the
    // next case, and the case is not run again in a fresh one. A guard that
    // failed may have been left half on the page: that browser closes.
    // (No-save cases no longer reuse a kept browser, so no guard fails in one.)
    let mut rerun_fresh = was_reused;
    if let Some(before) = before.filter(|_| blocked_before_it_began(&rec) && !go.cancel.load(Ordering::SeqCst)) {
        rerun_fresh = false;
        let keep_as_was = !rec.reason.starts_with(crate::browser::save_guard::SETUP_FAILED);
        let closing = Instant::now();
        if keep_as_was {
            *kept = Some(KeptBrowser { driver: d, lease, ended: before });
        } else {
            browsers.close(d).await;
            drop(lease);
        }
        let phases = rec.phases.get_or_insert_with(CasePhases::default);
        phases.open_ms = 0;
        phases.close_ms = if keep_as_was { 0 } else { ms(closing.elapsed()) };
        phases.total_ms = ms(opening.elapsed());
        crate::applog::info(format!("{}: {}", who(case_id), phases.line()));
        return Ok((rec, rerun_fresh));
    }
    // How the case ended decides whether its browser stays open for the
    // next one. A stop asked for after the case ends it too.
    let mut ended = kept_browser::ended_from(&rec, go.script, go.account);
    ended.stopped |= go.cancel.load(Ordering::SeqCst);
    let mut keep = kept_browser::may_keep(&ended) && go.account.is_some_and(|key| lease.holds(go.root, key));
    if keep {
        // The case's own pages may have re-issued the sign-in's session
        // cookie (backlog 44b): the print is taken again when the sign-in is
        // provably the same one, and a browser whose print could not be
        // taken again may keep a print that has gone stale: the next case's
        // check then finds it changed and opens fresh.
        let who_key = go.account.map(str::to_string);
        // Kept only when the print was taken again, or when the sign-in left
        // no identity cookie to compare (a site without PeoplesHR's) and the
        // lease still holds a print: the next case's check compares the
        // cookies and the page again. Every other decline (the steps touch
        // the sign-in, the identity cookie changed, the page is not signed
        // in, the cookies could not be read) closes the browser.
        let retook = super::replay_to::retake_after_steps(&mut d, go.root, go.organization, go.project, go.script, i32::MAX, &who_key, &mut lease, go.timing).await;
        keep = match retook {
            super::replay_to::Retake::Retook => true,
            super::replay_to::Retake::NoIdentityCookie => lease.sign_in_print().is_some(),
            super::replay_to::Retake::Declined => false,
        };
    }
    // `run_case_reusing` has already waited for a download still
    // arriving, once, so the browser closes now.
    let closing = Instant::now();
    if keep {
        *kept = Some(KeptBrowser { driver: d, lease, ended });
    } else {
        browsers.close(d).await;
        drop(lease);
    }
    let close_ms = if keep { 0 } else { ms(closing.elapsed()) };
    // Open to close. The case's own parts are measured inside it, so
    // a case that never got as far as its steps still says how long
    // the browser took.
    let phases = rec.phases.get_or_insert_with(CasePhases::default);
    phases.open_ms = open_ms;
    phases.close_ms = close_ms;
    phases.total_ms = ms(opening.elapsed());
    crate::applog::info(format!("{}: {}", who(case_id), phases.line()));
    Ok((rec, rerun_fresh))
}

/// Run a selection with no module or run account per case - the shape
/// every caller used before module paths.
#[allow(clippy::too_many_arguments)]
pub async fn run_selection<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    organization: &str,
    project: &str,
    run: &mut LocalRun,
    cases: &[(i32, String)],
    timing: &Timing,
    cancel: &AtomicBool,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
) -> Result<(), String> {
    let cases: Vec<CaseToRun> =
        cases.iter().map(|(case_id, title)| CaseToRun { case_id: *case_id, title: title.clone(), module: None }).collect();
    run_cases(browsers, root, organization, project, run, &cases, None, false, timing, cancel, progress).await
}

/// `run_cases_checked` with no database for preconditions: a case that
/// has any is Blocked with `preconditions::NEED_DB`, and every other case
/// runs as it always has.
#[allow(clippy::too_many_arguments)]
pub async fn run_cases<B: Browsers>(
    browsers: &mut B,
    root: &Path,
    organization: &str,
    project: &str,
    run: &mut LocalRun,
    cases: &[CaseToRun],
    run_account: Option<&str>,
    retry_transient: bool,
    timing: &Timing,
    cancel: &AtomicBool,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
) -> Result<(), String> {
    let no_db: preconditions::PreconditionDb<preconditions::NoDb> =
        preconditions::PreconditionDb::Missing(preconditions::NEED_DB.to_string());
    run_cases_checked(
        browsers,
        root,
        organization,
        project,
        run,
        cases,
        run_account,
        retry_transient,
        timing,
        cancel,
        &no_db,
        progress,
    )
    .await
}

/// Run a whole selection, one fresh browser each, saving the run after
/// every case so a crash or a stop loses nothing. `run_account`, the
/// account the person picked for the run, signs in every case - over the
/// account a script names, which only decides when nothing was picked. A
/// `sign_in` step inside a script still changes to the account it names.
/// The module paths file
/// is read once, first: an unreadable one stops the run before any
/// browser opens. With `retry_transient`, a case whose failure looked
/// transient (`transient::is_transient`) runs once more in a fresh browser.
/// A case with preconditions has them checked against `precondition_db`
/// before its browser opens; one not met Blocks the case with its sentence
/// (`preconditions::check_case`), it never signs in, and the run goes on.
/// While the Database Access module is off (`PreconditionDb::ReadingOff`) none
/// is checked, and such a case runs carrying the `notice` that says so.
/// After the preconditions and before its browser opens, a case that uses
/// fixtures is prepared (`setup::prepare_case`): a setup fixture that is
/// not saved, a shared fixture never built or a setup run that failed Blocks it with
/// that sentence, and its setup's browser comes from `browsers` too.
#[allow(clippy::too_many_arguments)]
pub async fn run_cases_checked<B: Browsers, P: StageDb + DbRows>(
    browsers: &mut B,
    root: &Path,
    organization: &str,
    project: &str,
    run: &mut LocalRun,
    cases: &[CaseToRun],
    run_account: Option<&str>,
    retry_transient: bool,
    timing: &Timing,
    cancel: &AtomicBool,
    precondition_db: &preconditions::PreconditionDb<P>,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
) -> Result<(), String> {
    run_cases_planned(
        browsers,
        root,
        organization,
        project,
        run,
        cases,
        run_account,
        retry_transient,
        timing,
        cancel,
        precondition_db,
        &[],
        &mut NeverPauses,
        progress,
    )
    .await
}

/// [`run_cases_checked`] with the plan's pauses (design §3, run batches).
/// Before a case that a pause in `resets` names, once the case before it
/// has ended and its browser has closed, the run pauses at `gate`; a pause
/// before Batch 1 (settings to set) comes before the first case opens
/// anything. Continue runs the
/// next phase; Stop (or the run's own Stop while paused) ends the run
/// there, with every case left recorded as not run
/// (`stopped_at_pause`). Each pause is kept in `run.resets` with how long
/// it lasted and how it ended. `cases` are in the order to run them.
///
/// Boxed here (the future is made in this frame and moved to the heap before
/// it is left) because in a debug build every level above a big future keeps
/// copies of it in its own frame, and this is the top of the run's stack of
/// them: the guard in `tests/suite/stack_budget.rs` holds the whole path.
#[allow(clippy::too_many_arguments)]
pub fn run_cases_planned<'a, B: Browsers, P: StageDb + DbRows, G: ResetGate>(
    browsers: &'a mut B,
    root: &'a Path,
    organization: &'a str,
    project: &'a str,
    run: &'a mut LocalRun,
    cases: &'a [CaseToRun],
    run_account: Option<&'a str>,
    retry_transient: bool,
    timing: &'a Timing,
    cancel: &'a AtomicBool,
    precondition_db: &'a preconditions::PreconditionDb<P>,
    resets: &'a [Pause],
    gate: &'a mut G,
    progress: &'a mut (dyn FnMut(ReplayProgress) + Send),
) -> std::pin::Pin<Box<impl std::future::Future<Output = Result<(), String>> + 'a>> {
    // Boxed where it is made, and wrapped out here rather than inside the
    // block: every frame it passes through by value in a debug build keeps a
    // copy of it (`stack_budget`).
    let cases = closed_errors::collecting(Box::pin(run_cases_planned_in(
        browsers, root, organization, project, run, cases, run_account, retry_transient, timing, cancel, precondition_db, resets, gate, progress,
    )));
    let cases = area_learning::collecting(cases);
    Box::pin(async move { cases.await.0 .0 })
}

#[allow(clippy::too_many_arguments)]
async fn run_cases_planned_in<B: Browsers, P: StageDb + DbRows, G: ResetGate>(
    browsers: &mut B,
    root: &Path,
    organization: &str,
    project: &str,
    run: &mut LocalRun,
    cases: &[CaseToRun],
    run_account: Option<&str>,
    retry_transient: bool,
    timing: &Timing,
    cancel: &AtomicBool,
    precondition_db: &preconditions::PreconditionDb<P>,
    resets: &[Pause],
    gate: &mut G,
    progress: &mut (dyn FnMut(ReplayProgress) + Send),
) -> Result<(), String> {
    // Where this run's `expect_database` steps are asked: the place its
    // preconditions are.
    let db_source = precondition_db.source();
    // What this run has learned about the database for needed records; gone with the run.
    let needs_memory = super::needs_records::RunMemory::default();
    // Each error says for itself where the run got to, so the command can
    // pass it on as it is: this one stops the run before any case.
    let nav_file = nav::load_nav(root, organization, project).map_err(|e| format!("the run did not start: {e}"))?;
    let sign_in_recipe = if nav_file.modules.is_empty() {
        None
    } else {
        // An unreadable recipe gives no route here; the case's own sign-in
        // (step 0, `signin::prepare`) then fails with the read error itself.
        recipe::load_effective_recipe(root, organization, project).ok()
    };
    let total = cases.len() as u32;
    let run_id = run.id.clone();
    let mut save_error: Option<String> = None;
    // Where this call's cases start, so the evidence below counts only
    // what THIS run did, even into a run record that already held some.
    let first = run.cases.len();
    // Read once: the product bugs a case works around ride on its result.
    let quirks = quirks::load_quirks(root, organization, project).unwrap_or_default();
    let video = VideoPlan::new(browsers.keep_failed_video());

    // The signed-in browser the case before left open for the next case on
    // the same account, with the account's lease. At most one, closed on
    // every way out of the loop.
    let mut kept: Option<KeptBrowser<B::D>> = None;
    // Whether a pause or a network wait came before the case now starting.
    let mut paused;

    'cases: for (i, case) in cases.iter().enumerate() {
        paused = false;
        if cancel.load(Ordering::SeqCst) {
            close_kept(browsers, &mut kept).await;
            break;
        }
        // A pause before this case's batch: the case before it has ended
        // and its browser is closed (or nothing has started yet, before
        // Batch 1), so the person can set and put things back now.
        if let Some(reset) = resets.iter().find(|r| r.before_case_id == case.case_id && (i > 0 || r.names.is_empty())) {
            let remaining: Vec<i32> = cases[i..].iter().map(|c| c.case_id).collect();
            crate::applog::info(format!(
                "Auto-run unattended: paused before case {} (batch {})",
                case.case_id, reset.batch
            ));
            // The person sets things at a pause: nothing stays open across it.
            close_kept(browsers, &mut kept).await;
            paused = true;
            let waiting = Instant::now();
            let go_on = gate.wait(reset, &remaining, cancel).await && !cancel.load(Ordering::SeqCst);
            let waited_ms = u32::try_from(waiting.elapsed().as_millis()).unwrap_or(u32::MAX);
            run.resets.push(ResetRecord {
                before_case_id: reset.before_case_id,
                batch: reset.batch,
                set: reset.set.clone(),
                names: reset.names.clone(),
                changed_by: reset.changed_by.clone(),
                waited_ms,
                outcome: if go_on { RESET_CONTINUED } else { RESET_STOPPED }.to_string(),
            });
            crate::applog::info(format!(
                "Auto-run unattended: the pause before case {} {} after {waited_ms} ms",
                case.case_id,
                if go_on { "continued" } else { "stopped the run" },
            ));
            if !go_on {
                for (k, rest) in cases.iter().enumerate().skip(i) {
                    let record = stopped_at_reset(root, rest, reset.batch);
                    let count = record.steps.len() as u32;
                    run.cases.push(record);
                    progress(tell(&run_id, k as u32, total, rest.case_id, &rest.title, "done", 0, count, ""));
                }
                if let Err(e) = store::save_run(root, run) {
                    save_error.get_or_insert(e);
                }
                break;
            }
            // The pause is on disk before the next case starts.
            if let Err(e) = store::save_run(root, run) {
                save_error.get_or_insert(e);
            }
        }
        // The company network, before the case starts: a dropped VPN is
        // waited out here rather than failing the case.
        if !cancel.load(Ordering::SeqCst) && gate.network().await == Network::Unreachable {
            close_kept(browsers, &mut kept).await;
            paused = true;
            let end = pause_for_network(gate, run, case.case_id, cancel).await;
            if let Some(why) = network_end_reason(end) {
                if let Some(e) = leave_for_network(root, cases, i, why, run, total, Built::default(), Default::default(), &Default::default(), &mut *progress) {
                    save_error.get_or_insert(e);
                }
                break 'cases;
            }
            needs_memory.network_back();
            if let Err(e) = store::save_run(root, run) {
                save_error.get_or_insert(e);
            }
        }
        let index = i as u32;
        let (case_id, title) = (case.case_id, case.title.as_str());
        // Its script is not deleted while the case runs.
        // (It is held through a network wait too: the case is run again after it.)
        let _replaying = store::replaying(case_id);
        // The script's own step count, not what the case actually ran -
        // it must read the same on every phase of a case, including
        // "done", whether the browser opened or the case has a script at
        // all. 0 only when there is genuinely no script to count.
        let mut count = 0u32;
        let mut network_reruns = 0u32;
        // Kept across the tries of this case: a later try finds what an
        // earlier one built, and the record still has to say so.
        let mut built = Built::default();
        // What was closed for this case, over every try of it: its setups
        // and builds, its sign-in, trip and steps.
        closed_errors::take();
        let mut closed = closed_errors::ClosedErrors::new();
        // What the case is told of the side: its setups' and builds' trips over
        // every try, and the trips of the last try alone.
        area_learning::take();
        let mut prepared_said = area_learning::Said::default();
        let mut tried_said;
        let record = loop {
            tried_said = area_learning::Said::default();
            let record = match store::load_script(root, case_id) {
                Err(why) => unrun(case_id, title, "", format!("the script could not be read: {why}")),
                Ok(None) => unrun(case_id, title, "", "this case has no script on this machine".into()),
                Ok(Some(script)) => {
                    count = script.case_steps().count() as u32;
                    let account = run_account.or(script.account.as_deref());
                    // Where the case starts, then the records it relies on -
                    // both before its browser opens, so a case that cannot
                    // start never signs in.
                    let mut notice = None;
                    let may = case_start::may_build(false);
                    let mut records = RecordValues::default();
                    let ready = match nav::route_for(&nav_file, script.area.as_deref(), case.module.as_deref(), account) {
                        Err(why) => Err(why),
                        Ok(path) => {
                            // A missing needed record is built here, in a
                            // browser of its own; a browser kept from the
                            // case before closes first. Boxed: a build holds
                            // the sign-in and the step runner.
                            let mut way = |_: String| std::future::ready(());
                            let got = Box::pin(needs_build::ready_case(
                                browsers,
                                Some(&mut kept),
                                precondition_db,
                                root,
                                organization,
                                project,
                                &script,
                                run_account,
                                &run_id,
                                may,
                                &needs_memory,
                                timing,
                                cancel,
                                &mut way,
                            ))
                            .await;
                            built.add_records(&got.check.built);
                            built.add_not_listed(&got.check.not_listed);
                            notice = got.check.notice;
                            records = got.records;
                            match got.check.blocked {
                                Some(why) => Err(why),
                                // Then its fixtures: the shared drafts' values
                                // and the setup's own run,
                                // in a browser of its own that is closed, and its
                                // lease let go, before the case's browser opens.
                                None => {
                                    // A setup of the kept browser's account
                                    // runs in that browser; any other closes
                                    // it first (`prepare_case_kept`).
                                    let data = setup::CaseData { records: &records, memory: &needs_memory, may };
                                    match Box::pin(setup::prepare_case_kept(browsers, &mut kept, root, organization, project, &script, &data, timing, cancel))
                                        .await
                                    {
                                        Ok(prepared) => {
                                            built.add_fixtures(&prepared.built);
                                            built.add_not_listed(&prepared.not_listed);
                                            Ok((path, prepared.script))
                                        }
                                        Err(not) => {
                                            built.add_fixtures(&not.built);
                                            built.add_not_listed(&not.not_listed);
                                            Err(not.why)
                                        }
                                    }
                                }
                            }
                        }
                    };
                    let data = setup::CaseData { records: &records, memory: &needs_memory, may };
                    prepared_said.add(&area_learning::take());
                    let mut record = match ready {
                        // A Stop while the case's data was prepared is a
                        // stop, not a case that could not start.
                        Err(_) if cancel.load(Ordering::SeqCst) => stopped_before_start(&script, account),
                        Err(why) => blocked_before_start(&script, account, why),
                        // The case runs from the copy with its fixture values in;
                        // the saved script is never changed.
                        Ok((path, ready)) => {
                            // A path but no recipe: the sign-in fails first and
                            // says what to add, so no route is needed.
                            let route = path
                                .zip(sign_in_recipe.as_ref())
                                .map(|(p, r)| Route::new(r, p.clone()).teaching(root, organization, project));
                            let at = Place { run_id: &run_id, index, total, case_id, title, count };
                            let go = Go { video: &video, root, organization, project, script: &ready, data: &data, account, route: route.as_ref(), timing, cancel, db: &db_source };
                            // Whether the browser the case before kept can be
                            // used; either way the app log says which.
                            let next = kept_browser::Next { account, has_route: route.is_some(), pause_between: paused, no_save: script.no_save };
                            let decision = kept_browser::may_reuse(kept.as_ref().map(|k| &k.ended), &next);
                            match &decision {
                                Ok(()) => crate::applog::info(format!("{}: uses the browser the case before kept", who(case_id))),
                                Err(why) => crate::applog::info(format!("{}: opens a fresh browser ({why:?})", who(case_id))),
                            }
                            let first = Box::pin(one_go(browsers, &go, &script, &at, progress, &mut kept, decision.is_ok(), &mut built))
                                .await
                                .unwrap_or_else(|why| unrun(case_id, title, "Blocked", format!("the browser did not open: {why}")));
                            tried_said = area_learning::take();
                            // One more go, from sign-in in a fresh browser, for a
                            // failure that looked transient - once, never again,
                            // and never after a stop. It gets a fresh draft: the
                            // setup runs again first (the first go may have
                            // changed its draft), and a setup that cannot run
                            // keeps the first go's record. A fresh rerun
                            // (`one_go`) whose setup could not start has
                            // `retried` set and is skipped; a normal fresh
                            // rerun can still take the transient retry.
                            let looked_transient = if retry_transient && first.retried.is_none() { {
                                let components = super::components::load_components(root, organization, project).unwrap_or_default();
                                transient::is_transient_with(&first, Some(&ready), &components)
                            } } else { None };
                            match looked_transient {
                                Some(why) if !cancel.load(Ordering::SeqCst) => {
                                    // The second go is always in a fresh browser.
                                    close_kept(browsers, &mut kept).await;
                                    let again = setup::prepare_case(browsers, root, organization, project, &script, &data, timing, cancel).await;
                                    prepared_said.add(&area_learning::take());
                                    match again {
                                        Err(not) => {
                                            built.add_fixtures(&not.built);
                                            built.add_not_listed(&not.not_listed);
                                            transient::retry_not_started(first, &not.why)
                                        }
                                        Ok(again) => {
                                            built.add_fixtures(&again.built);
                                            built.add_not_listed(&again.not_listed);
                                            let go = Go { script: &again.script, ..go };
                                            match Box::pin(one_go(browsers, &go, &script, &at, progress, &mut kept, false, &mut built)).await {
                                                Ok(second) => {
                                                    tried_said = area_learning::take();
                                                    // The first go's video is of a try that is no longer the record.
                                                    if let Some(v) = first.video.as_deref() {
                                                        store::discard_video(root, v);
                                                    }
                                                    transient::after_retry(why, first.duration_ms, second)
                                                }
                                                // No second go to keep: the first go's
                                                // steps and evidence stay the record.
                                                Err(open) => transient::retry_not_started(
                                                    first,
                                                    &format!("the browser did not open: {open}"),
                                                ),
                                            }
                                        }
                                    }
                                }
                                _ => first,
                            }
                        }
                    };
                    // Said on the record whichever way the case went, so the
                    // review and the report show the checks were skipped.
                    record.notice = notice;
                    record.built = built.names();
                    record.not_listed = built.not_listed();
                    record.product_bugs = quirks::product_bugs_for(&quirks, case.case_id);
                    record
                }
            };
            let mut record = record;
            closed_errors::add(&mut closed, &closed_errors::take());
            record.closed_errors = closed.clone();
            // A case that did not get as far as its browser said it preparing.
            prepared_said.add(&area_learning::take());
            let mut said = prepared_said.clone();
            said.add(&tried_said);
            record.notice = area_learning::on_notice(record.notice.take(), &said);
            // A failure while the database server is silent is the network, not
            // the case: wait, then run the case again - a few times at most.
            // With the server answering (or nothing to check) the record stays
            // exactly as it was.
            if !cancel.load(Ordering::SeqCst)
                && matches!(record.proposed.as_str(), "Failed" | "Blocked")
                && gate.network().await == Network::Unreachable
            {
                if network_reruns < MAX_NETWORK_RERUNS {
                    network_reruns += 1;
                    // This record is dropped: so is the video it wrote.
                    drop_video(root, &record);
                    close_kept(browsers, &mut kept).await;
                    paused = true;
                    let end = pause_for_network(gate, run, case_id, cancel).await;
                    if let Some(why) = network_end_reason(end) {
                        if let Some(e) = leave_for_network(root, cases, i, why, run, total, built.clone(), closed.clone(), &said, &mut *progress) {
                            save_error.get_or_insert(e);
                        }
                        break 'cases;
                    }
                    needs_memory.network_back();
                    if let Err(e) = store::save_run(root, run) {
                        save_error.get_or_insert(e);
                    }
                    continue;
                }
                record.reason.push_str(NETWORK_EVERY_TIME);
            }
            // A marked step that passed this time: the mark goes, and the
            // case's own record says so. Bookkeeping - it never fails the run.
            if let Some(step_number) = super::defects::clear_if_passed(root, &record) {
                record.reason = super::defects::append_cleared(&record.reason, step_number);
            }
            break record;
        };
        let proposed = record.proposed.clone();
        if let Some(o) = super::proven::outcome_of_record(&record) {
            super::proven::note_outcome(root, case_id, o);
        }
        run.cases.push(record);
        run.video_unavailable |= video.found_unable();
        if let Err(e) = store::save_run(root, run) {
            save_error.get_or_insert(e);
        }
        progress(tell(&run_id, index, total, case_id, title, "done", 0, count, &proposed));
    }

    // Whichever way the loop ended, no browser stays open and no account
    // stays held.
    close_kept(browsers, &mut kept).await;

    // Old pictures go once, now every case is saved - after a Stop or a
    // failed case too, since the loop above ends the same way for all.
    store::prune_old_shots(root);

    // What the run says about the project's quirks: a note filed with a
    // repair is confirmed by its steps passing, or doubted by them failing
    // the same way again. Bookkeeping on text an assistant reads - it never
    // changes a script, and a quirks file it cannot write never fails the
    // run (it is logged).
    super::quirks::record_run_evidence(root, organization, project, &run.cases[first..], super::sessions::now_ms());

    // Every case ran by now: only the save failed, and the words say so.
    save_error.map_or(Ok(()), |e| Err(format!("the run finished but could not be saved: {e}")))
}
