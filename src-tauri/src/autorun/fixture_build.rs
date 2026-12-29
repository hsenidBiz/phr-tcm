//! Running a fixture in front of a case (`setup::prepare_case`): the case's
//! own setup, or a shared fixture's first build. Both go through
//! `run_before_case`.
//!
//! A shared fixture is built where the run may (`setup::CaseData::may`, a test
//! environment, a script that may save), once per run (`RunMemory`), and only
//! when what it makes will carry the test prefix and reach the Clean up list.
//! Every one a case needs is checked before the first is built. A sentence
//! about a build carries no captured value, no response and no address.

use super::kept_browser::{close_kept, KeptBrowser};
use super::needs_build::{MakeWay, MAY_BE_LEFT, STOPPED};
use super::needs_records::{Build, RunMemory};
use super::replay::Browsers;
use super::replay_to::signed_in_here_why;
use super::setup::{not_built, with_templates, Current, FixtureValues};
use crate::api_templates::fixture::{naming_problems, unlisted_creating_step};
use crate::api_templates::fixture_run::{self, run_fixture_for, run_fixture_in, Clock, FixtureReport, NOT_RECORDED};
use crate::api_templates::fixture_store;
use crate::api_templates::here::{self, Here, HereFailure, TrySource};
use crate::api_templates::runner::{claim, API_TEMPLATE_BUSY, SIGN_IN, TOKEN_PAGE};
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Whether the setup of `account` may run in the kept browser: it is kept
/// for that account and still stands signed in as it. Any other kept
/// browser is closed here (never two signed-in browsers), so the setup runs
/// in one of its own.
async fn kept_serves<B: Browsers>(
    browsers: &mut B,
    kept: &mut Option<KeptBrowser<B::D>>,
    root: &Path,
    org: &str,
    project: &str,
    account: &str,
    timing: &Timing,
) -> bool {
    let Some(k) = kept.as_mut() else { return false };
    if k.ended.account.as_deref() != Some(account) {
        close_kept(browsers, kept).await;
        return false;
    }
    let checked =
        signed_in_here_why(&mut k.driver, root, org, project, account, &Some(account.to_string()), &k.lease, timing).await;
    match checked {
        Ok(()) => true,
        Err(why) => {
            crate::applog::info(format!("the browser the case before kept is not used for a fixture run: {}", why.reason()));
            close_kept(browsers, kept).await;
            false
        }
    }
}

/// What one fixture run in front of a case came to.
pub(super) enum BeforeCase {
    /// The one-at-a-time template slot is taken: nothing was looked at.
    Busy,
    /// The run's own checks refused it: no browser. `before` is what was
    /// known of the fixture on this environment.
    Refused { before: Here, why: String },
    /// Stopped before it started.
    Stopped,
    /// A shared build only, looked at again once the slot was held: its
    /// values are there now, or this is no longer a test environment.
    BuiltElsewhere,
    NotATestEnvironment,
    Ran { before: Here, report: Box<FixtureReport> },
}

/// What a fixture is run for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum For {
    /// The case's own setup.
    Setup,
    /// A shared fixture's first build.
    Build,
}

/// The run's own checks of `now` before any browser, with what was known of
/// the fixture here before them. A refusal that counts is noted against it.
fn would_start(root: &Path, org: &str, project: &str, now: &Current) -> (Here, Result<(), String>) {
    let f = &now.fixture;
    let state = here::load_state(root, org, project);
    let before = here::fixture_here(&state, f, &|id| now.templates.iter().flatten().find(|t| t.id == id).cloned());
    let checked = fixture_run::ready_to_run(root, org, project, f, Some(&now.templates)).map_err(|refused| {
        if refused.counts {
            let failure = HereFailure { at: crate::applog::stamp(), step: None, detail: Some(refused.why.clone()), reason: None };
            here::note_fixture_run(root, org, project, f, &refused.templates, false, Some(failure), TrySource::Plain);
        }
        refused.why
    });
    (before, checked)
}

/// Whether the active environment is marked as a test environment.
pub(super) fn on_a_test_environment(root: &Path) -> bool {
    crate::environments::active(root).is_ok_and(|e| e.test_environment)
}

/// Runs a fixture in front of case `id`: the case's setup, or a shared
/// fixture's first build. It holds the one-at-a-time template slot, makes
/// the run's own checks, then runs in the kept browser when it is the
/// fixture's account and still signed in, and otherwise in a browser of its
/// own, after `way` has let go of the account. A kept browser it failed in
/// is closed. A build first looks again, with the slot held, at whether it is
/// still wanted and still allowed.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_before_case<B: Browsers>(
    browsers: &mut B,
    kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    now: &Current,
    id: i32,
    purpose: For,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
) -> BeforeCase {
    let mut kept = kept;
    let Some(_claim) = claim() else {
        return BeforeCase::Busy;
    };
    // The templates read with the fixture, never read again: what runs is
    // exactly what was checked.
    let f = &now.fixture;
    if purpose == For::Build {
        if fixture_store::current_outputs(root, org, project, &f.id).is_some() {
            return BeforeCase::BuiltElsewhere;
        }
        if !on_a_test_environment(root) {
            return BeforeCase::NotATestEnvironment;
        }
    }
    let (before, checked) = would_start(root, org, project, now);
    if let Err(why) = checked {
        return BeforeCase::Refused { before, why };
    }
    if cancel.load(Ordering::SeqCst) {
        return BeforeCase::Stopped;
    }
    // The kept browser, when it is the fixture's own account and still
    // signed in; otherwise it is closed here and the fixture opens its own.
    let in_kept = match kept.as_deref_mut() {
        Some(slot) => kept_serves(browsers, slot, root, org, project, &f.account, timing).await,
        None => false,
    };
    let report = match kept.as_deref_mut().and_then(|slot| slot.as_mut()).filter(|_| in_kept) {
        // The lease the kept browser holds is the account's: none is taken
        // again, and nothing signs in.
        Some(k) => {
            Box::pin(run_fixture_in(
                &mut k.driver,
                root,
                org,
                project,
                f,
                timing,
                limit,
                retry_pauses,
                clock,
                Some(id),
                Some(&now.templates),
                Some(cancel),
                TrySource::Plain,
            ))
            .await
        }
        None => {
            way.make_way(f.account.clone()).await;
            if cancel.load(Ordering::SeqCst) {
                return BeforeCase::Stopped;
            }
            Box::pin(run_fixture_for(
                browsers,
                root,
                org,
                project,
                f,
                timing,
                limit,
                retry_pauses,
                clock,
                Some(id),
                Some(&now.templates),
                Some(cancel),
                TrySource::Plain,
            ))
            .await
        }
    };
    if in_kept && !report.ok {
        // A browser a fixture failed in is not kept for the case.
        if let Some(slot) = kept.as_deref_mut() {
            close_kept(browsers, slot).await;
        }
    }
    let (what, after) = match purpose {
        For::Setup => ("setup", "the setup"),
        For::Build => ("shared", "the fixture build"),
    };
    if in_kept && report.ok {
        // The fixture's pages may have re-issued the sign-in's session
        // cookie: the print is taken again under the same guard a case's
        // steps use, so the case's own check of the browser finds it the
        // same. One that cannot be taken again keeps the old print, and the
        // case's check then opens a fresh browser.
        if let Some(k) = kept.as_deref_mut().and_then(|slot| slot.as_mut()) {
            if let Ok(recipe) = super::recipe::load_effective_recipe(root, org, project) {
                let _ = super::replay_to::retake_if_same_sign_in(&mut k.driver, &recipe, &f.account, &mut k.lease, timing, id, after).await;
            }
        }
    }
    let outcome = if report.ok { "ran" } else { "failed" };
    crate::applog::info(format!("case {id}: {what} fixture {} {outcome}, {} made", f.id, report.made.len()));
    let report = Box::new(report);
    BeforeCase::Ran { before, report }
}

/// The Blocked sentence for a shared fixture that never ran and whose first
/// build, for this case or an earlier one of the run, did not work.
fn not_built_because(name: &str, why: &str) -> String {
    format!("{}, and building it failed: {why}", not_built(name))
}

/// The Blocked sentence for a shared fixture this run built whose values
/// cannot be read back.
pub(super) fn built_unread(name: &str) -> String {
    format!("fixture {name} was built in this run, but its values could not be read - see Settings, Logs")
}

/// Why `f` must never be built by a run, however it would go: what it makes
/// would not be found by Clean up.
fn must_not_be_built(now: &Current) -> Option<String> {
    if !naming_problems(&now.fixture).is_empty() {
        return Some("what it names as created would not carry the test prefix - open it in API Templates and correct it".to_string());
    }
    unlisted_creating_step(&now.fixture, &now.templates)
        .map(|n| format!("step {n} makes a record it does not name for Clean up, so it must be run from API Templates"))
}

/// A sentence that names an address is not said on a case.
fn without_addresses(why: String) -> String {
    if why.contains("://") {
        return "its reason names an address - run it from API Templates, Fixtures to read it".to_string();
    }
    why
}

/// Why a build stopped, for the case's sentence: the failed step's short
/// reason, never what the run captured or what the application answered.
fn why_in_short(report: &FixtureReport) -> String {
    let why = match report.steps.iter().position(|step| !step.ok) {
        Some(at) => {
            let step = &report.steps[at];
            let failed = step.failed.as_deref().unwrap_or("an unknown point");
            format!("step {}: failed at {failed}: {}", at + 1, step.short_reason().unwrap_or_default())
        }
        // A step that could not be made from what the ones before it gave.
        None if !report.steps.is_empty() => format!("step {} could not be sent", report.steps.len() + 1),
        None => report.message(),
    };
    without_addresses(why)
}

/// The shared fixtures among `fixtures` that have no outputs, as saved now:
/// the ones a start builds first. `Err` is `not_built` for one that is not
/// saved, which nothing can build.
pub(super) fn never_built(
    root: &Path,
    org: &str,
    project: &str,
    fixtures: &BTreeMap<String, FixtureValues>,
) -> Result<Vec<Current>, String> {
    fixtures
        .iter()
        .filter(|(_, values)| values.outputs.is_none())
        .map(|(id, values)| {
            let saved = fixture_store::load(root, org, project, id).ok().flatten();
            saved.map(|f| with_templates(root, org, project, f)).ok_or_else(|| not_built(&values.name))
        })
        .collect()
}

/// Builds each of `to_build` for case `id`, once none of them would be
/// refused; the names of those it built. `Err` is the Blocked sentence.
#[allow(clippy::too_many_arguments)]
pub(super) async fn build_shared<B: Browsers>(
    browsers: &mut B,
    mut kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    to_build: &[Current],
    id: i32,
    memory: &RunMemory,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
    limit: Duration,
    retry_pauses: &[Duration],
    clock: Clock,
    built: &mut Vec<String>,
    not_listed: &mut Vec<String>,
) -> Result<(), String> {
    let failed_before = to_build.iter().find_map(|now| match memory.fixture_build_of(&now.fixture.id) {
        Some(Build::Failed { why, .. }) => Some(why),
        _ => None,
    });
    if let Some(why) = failed_before.or_else(|| super::divergences::needs_ruling(root, org, project, id)) {
        return Err(why);
    }
    for now in to_build {
        let refused = must_not_be_built(now).or_else(|| would_start(root, org, project, now).1.err());
        if let Some(why) = refused {
            return Err(not_built_because(&now.fixture.name, &without_addresses(why)));
        }
    }

    for now in to_build {
        let f = &now.fixture;
        if cancel.load(Ordering::SeqCst) {
            return Err(STOPPED.to_string());
        }
        // Boxed: the sign-in and the template runner are large futures.
        let ran = Box::pin(run_before_case(
            browsers,
            kept.as_deref_mut(),
            root,
            org,
            project,
            now,
            id,
            For::Build,
            timing,
            cancel,
            way,
            limit,
            retry_pauses,
            clock,
        ))
        .await;
        // What was made is named even when a stop lands right after.
        if matches!(&ran, BeforeCase::Ran { report, .. } if report.ok) {
            memory.note_fixture_build(f.id.clone(), Build::Built);
            built.push(f.name.clone());
        }
        // A record it may have made that is not on the Clean up list: one
        // with no id captured, or the list not written.
        let left = matches!(&ran, BeforeCase::Ran { report, .. }
            if report.warnings.iter().any(|w| w == NOT_RECORDED)
                || (report.ok && report.made.len() < f.creates.len()));
        // A failed build says it in its sentence.
        let worked = matches!(&ran, BeforeCase::Ran { report, .. } if report.ok);
        if left && (worked || cancel.load(Ordering::SeqCst)) {
            not_listed.push(f.name.clone());
        }
        // A stop is nobody's failure: nothing about it is remembered.
        if cancel.load(Ordering::SeqCst) {
            return Err(STOPPED.to_string());
        }
        match ran {
            BeforeCase::BuiltElsewhere => {}
            BeforeCase::NotATestEnvironment => return Err(not_built(&f.name)),
            BeforeCase::Busy => return Err(not_built_because(&f.name, API_TEMPLATE_BUSY)),
            BeforeCase::Refused { why, .. } => return Err(not_built_because(&f.name, &without_addresses(why))),
            BeforeCase::Stopped => return Err(STOPPED.to_string()),
            BeforeCase::Ran { report, .. } if report.ok => {}
            BeforeCase::Ran { report, .. } => {
                let mut why = not_built_because(&f.name, &why_in_short(&report));
                if left {
                    why.push_str(MAY_BE_LEFT);
                }
                // One refused before the application was touched (the
                // account busy, no browser) is tried again.
                if report.steps.first().is_some_and(|step| !step.unreached) {
                    // Stopped at its sign-in or token page, it sent nothing.
                    let acted = report.steps.len() > 1
                        || !matches!(report.steps[0].failed.as_deref(), Some(SIGN_IN | TOKEN_PAGE));
                    memory.note_fixture_build(f.id.clone(), Build::Failed { why: why.clone(), acted });
                }
                return Err(why);
            }
        }
    }
    Ok(())
}
