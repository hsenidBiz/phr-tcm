//! Running a fixture in front of a case (`setup::prepare_case`): the case's
//! own setup, or a shared fixture's first build. Both go through
//! `run_before_case`.

use super::kept_browser::{close_kept, KeptBrowser};
use super::needs_build::MakeWay;
use super::replay::Browsers;
use super::replay_to::signed_in_here_why;
use super::setup::Current;
use crate::api_templates::fixture_run::{self, run_fixture_for, run_fixture_in, Clock, FixtureReport};
use crate::api_templates::here::{self, Here, HereFailure, TrySource};
use crate::api_templates::runner::claim;
use crate::browser::timing::Timing;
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
            crate::applog::info(format!("the browser the case before kept is not used for a setup: {}", why.reason()));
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
    Ran { before: Here, report: Box<FixtureReport> },
}

/// Runs a fixture in front of case `id`: the case's setup, or a shared
/// fixture's first build. It holds the one-at-a-time template slot, makes
/// the run's own checks, then runs in the kept browser when it is the
/// fixture's account and still signed in, and otherwise in a browser of its
/// own, after `way` has let go of the account. A kept browser it failed in
/// is closed. `what` names the fixture in the app log ("setup", "shared"),
/// and `after` what ran in the kept browser.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_before_case<B: Browsers>(
    browsers: &mut B,
    kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    now: &Current,
    id: i32,
    what: &str,
    after: &str,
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
    let state = here::load_state(root, org, project);
    let before = here::fixture_here(&state, f, &|id| now.templates.iter().flatten().find(|t| t.id == id).cloned());
    if let Err(refused) = fixture_run::ready_to_run(root, org, project, f, Some(&now.templates)) {
        if refused.counts {
            let failure = HereFailure { at: crate::applog::stamp(), step: None, detail: Some(refused.why.clone()), reason: None };
            here::note_fixture_run(root, org, project, f, &refused.templates, false, Some(failure), TrySource::Plain);
        }
        return BeforeCase::Refused { before, why: refused.why };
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
