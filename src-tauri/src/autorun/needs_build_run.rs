//! The build itself (`needs_build`): everything that can refuse, then a
//! browser of its own that signs in, makes the trip, runs the saved setup's
//! actions and lists what the saves answered with. The browser is closed and
//! the account let go before it returns, however it ends.

use super::kept_browser::{close_kept, KeptBrowser};
use super::lease::{Held, Holder};
use super::needs_build::{could_not, MakeWay, STOPPED};
use super::needs_records::{self, Need, NeedsOutcome};
use super::replay::Browsers;
use super::setup_find::{FoundRecord, RowSource};
use super::setups::{self, SavedSetup, SetupFile};
use super::test_made::{self, TestMade};
use super::{components, nav, runner, setup_find, setup_run, signin, CaseScript, NeededRecord, StepScript};
use crate::applog;
use crate::browser::actions::{Action, ActionOutcome};
use crate::browser::cdp::Driver;
use crate::browser::timing::Timing;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long between looks for a stop while waiting for an account.
const STOP_POLL: Duration = Duration::from_millis(100);

/// The longest a stopped build still waits for its save's answer.
const STOPPED_SAVE_WAIT: Duration = Duration::from_secs(3);

/// The find rule of one needed record, to ask as often as the build must.
pub(super) struct Looking<'a, S> {
    pub rows: &'a S,
    pub needed: &'a NeededRecord,
    pub file: &'a SetupFile,
    pub prefix: &'a str,
}

impl<S: RowSource> Looking<'_, S> {
    pub(super) async fn ask(&self) -> Need {
        needs_records::look(self.rows, self.needed, self.file, self.prefix).await
    }
}

/// How `build` ended.
pub(super) enum Left {
    /// The record was there once the account was held: nothing was built.
    Found(FoundRecord),
    /// The find rule could not be asked then: nothing was built.
    Look(NeedsOutcome),
    /// Refused before the application was touched, with the sentence.
    Refused(String),
    /// A browser reached the application.
    Tried(Attempt),
}

/// A build that reached the application.
pub(super) struct Attempt {
    /// Why it did not run clean, as the case says it.
    pub failed: Option<String>,
    /// At least one of the setup's actions ran.
    pub started: bool,
    /// The returned record, as (kind, name), when no save's answer listed it.
    pub unlisted: Option<(String, String)>,
    /// Something else it may have made is not on the test-made list.
    pub others_left: bool,
    /// What the trip to the area said the case must be told.
    pub said: Option<String>,
}

async fn stop_asked(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(STOP_POLL).await;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build<B: Browsers, S: RowSource, W: MakeWay>(
    browsers: &mut B,
    kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    run_account: Option<&str>,
    run_id: &str,
    saved: &SavedSetup,
    env: &crate::environments::Environment,
    looking: &Looking<'_, S>,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut W,
) -> Left {
    let name = &saved.name;
    let refused = |why: String| Left::Refused(could_not(why));
    let now = super::sessions::now_ms();
    let values = match setup_run::values_for(saved, &Map::new(), &env.test_prefix, now) {
        Ok(v) => v,
        // A run gives no values, so only a unique input has one.
        Err(problems) => {
            return refused(match saved.inputs.iter().find(|i| !i.unique) {
                Some(input) => format!("{name} needs a value for {}", input.name),
                None => problems.join(" "),
            })
        }
    };
    if let Err(why) = setup_run::recheck_actions(root, org, project, saved, &env.test_prefix) {
        // A refusal that would name an address is left out.
        let why = why.trim().trim_end_matches('.');
        let why = if why.contains("://") { String::new() } else { format!(": {why}") };
        return refused(format!("setup \"{name}\" needs saving again{why}"));
    }
    // A record outside the test prefix is never made, whatever the setups
    // file says it would make.
    let off_prefix = saved.creates.iter().any(|c| {
        let made = setup_run::filled(&c.name, &values);
        !made.trim().is_empty() && !setup_find::starts_with_prefix(&made, &env.test_prefix)
    });
    if off_prefix {
        return refused(format!("what setup \"{name}\" makes is not named with the test prefix"));
    }
    if let Some(area) = saved.area.as_deref() {
        if !nav::load_nav(root, org, project).is_ok_and(|n| nav::find_area(&n, area).is_some()) {
            return refused(nav::unrecorded_area(area));
        }
    }
    let component = components::Component {
        name: saved.name.clone(),
        description: saved.description.clone(),
        inputs: saved
            .inputs
            .iter()
            .map(|i| components::ComponentInput {
                name: i.name.clone(),
                kind: components::InputKind::Text,
                description: i.description.clone(),
            })
            .collect(),
        actions: saved.actions.clone(),
        tried_at: 0,
        tried_area: String::new(),
        version: 0,
        changes: 0,
    };
    let given: Map<String, Value> = values.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let Ok(actions) = components::expand(&component, &given) else {
        return refused(format!("setup \"{name}\" needs saving again: its values could not be put in"));
    };
    let Some(account) = [saved.account.as_deref(), run_account, script.account.as_deref()]
        .into_iter()
        .flatten()
        .find(|a| !a.trim().is_empty())
    else {
        return refused(format!("setup \"{name}\" has no account to sign in as"));
    };
    let (recipe, who) = match signin::prepare(root, org, project, account) {
        Ok(x) => x,
        Err(why) => {
            let why = if why.contains("://") { String::new() } else { format!(": {why}") };
            return refused(format!("setup \"{name}\" could not sign in as {account}{why}"));
        }
    };

    if let Some(kept) = kept {
        close_kept(browsers, kept).await;
    }
    way.make_way(account.to_string()).await;
    let mut lease = Held::new(Holder::Case { run: run_id.to_string() }, timing.lease_wait());
    let held = tokio::select! {
        held = lease.hold(root, account) => held,
        () = stop_asked(cancel) => return Left::Refused(STOPPED.to_string()),
    };
    if let Err(why) = held {
        return refused(why);
    }
    // Waiting for the account may have given someone else time to make it.
    match looking.ask().await {
        Need::NotThere => {}
        Need::Found(found) => return Left::Found(found),
        Need::Stop(outcome) => return Left::Look(outcome),
    }
    if cancel.load(Ordering::SeqCst) {
        return Left::Refused(STOPPED.to_string());
    }
    let mut d = match browsers.open().await {
        Ok(d) => d,
        Err(why) => return refused(format!("the browser did not open: {why}")),
    };
    d.start_capture();
    let attempt = Box::pin(run_actions(
        &mut d, root, org, project, script, saved, env, account, &recipe, &who, actions, &values, &mut lease, timing,
        cancel,
    ))
    .await;
    browsers.close(d).await;
    drop(lease);
    if attempt.failed.is_none() {
        if let Err(why) = setups::stamp_used(root, org, project, name, now) {
            applog::warn(format!("Auto Test setup {name}: its use could not be noted: {why}"));
        }
    }
    Left::Tried(attempt)
}

/// In the build's browser: the sign-in, the trip, the setup's actions, then
/// what their saves answered with goes on the test-made list.
#[allow(clippy::too_many_arguments)]
async fn run_actions<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    saved: &SavedSetup,
    env: &crate::environments::Environment,
    account: &str,
    recipe: &super::recipe::SignInRecipe,
    who: &super::accounts::Account,
    actions: Vec<Action>,
    values: &BTreeMap<String, String>,
    lease: &mut Held,
    timing: &Timing,
    cancel: &AtomicBool,
) -> Attempt {
    let name = &saved.name;
    let returned = saved.creates.get(saved.returns);
    let unlisted = returned.map(|c| (c.kind.clone(), setup_run::filled(&c.name, values)));
    let not_started = |why: String| Attempt {
        failed: Some(why),
        started: false,
        unlisted: unlisted.clone(),
        others_left: false,
        said: None,
    };
    let stopped = || not_started(STOPPED.to_string());
    if cancel.load(Ordering::SeqCst) {
        return stopped();
    }
    let signed = signin::sign_in_in_stoppable(d, root, recipe, who, timing, &lease.browser_words(), Some(cancel)).await;
    if cancel.load(Ordering::SeqCst) {
        return stopped();
    }
    if !signed.ok {
        return not_started(could_not(format!("setup \"{name}\" could not sign in as {account}")));
    }

    let mut current = Some(account.to_string());
    let mut said = None;
    match saved.area.clone() {
        None => {
            if !crate::ai_bridge::went_home(d, root, org, project, timing).await {
                return not_started(could_not("the browser could not go to the home page"));
            }
        }
        Some(area) => {
            let trip = vec![Action::ReturnToArea { area: Some(area) }];
            let outcomes = run_step(d, root, org, project, trip, &mut current, lease, timing, cancel).await;
            if outcomes.iter().any(|o| !o.ok) {
                return not_started(could_not(format!("the browser could not reach the area of setup \"{name}\"")));
            }
            said = outcomes
                .iter()
                .find(|o| super::area_learning::says_a_side(&o.detail))
                .map(|o| format!("setup \"{name}\": {}", o.detail));
        }
    }
    // After the trip: a save the page sent on the way is not the build's.
    let floor = super::sessions::now_ms();
    let kinds: Vec<String> = actions.iter().map(Action::kind).collect();
    // A guard or a loop first: a Stop that lands inside it is its outcome,
    // though a click it holds may have saved. Only a Stop already set when the
    // step began means nothing was done.
    let holds_others = matches!(
        actions.first(),
        Some(Action::WhenVisible { .. } | Action::WhenHidden { .. } | Action::RepeatWhileVisible { .. })
    );
    let stopped_already = cancel.load(Ordering::SeqCst);
    let outcomes = run_step(d, root, org, project, actions, &mut current, lease, timing, cancel).await;
    let started = outcomes.first().is_some_and(|o| !runner::ended_by_stop(o) || (holds_others && !stopped_already));
    let (listed, others_left) = if started {
        list_captured(d, root, env, script.case_id, saved, values, floor, timing, cancel).await
    } else {
        (false, false)
    };
    let failed = outcomes.iter().position(|o| !o.ok).map(|at| {
        let kind = kinds.get(at).map(String::as_str).unwrap_or_default();
        could_not(format!("setup \"{name}\" stopped at action {} ({kind})", at + 1))
    });
    Attempt { failed, started, unlisted: unlisted.filter(|_| !listed), others_left, said }
}

/// One step of the build, run as a case's step is. A step that could not run
/// at all is one failed outcome.
#[allow(clippy::too_many_arguments)]
async fn run_step<D: Driver>(
    d: &mut D,
    root: &Path,
    org: &str,
    project: &str,
    actions: Vec<Action>,
    current: &mut Option<String>,
    lease: &mut Held,
    timing: &Timing,
    cancel: &AtomicBool,
) -> Vec<ActionOutcome> {
    let step = StepScript {
        step_number: 1,
        actions,
        unchecked: Default::default(),
        cleanup: false,
        because: Vec::new(),
        by_auto_run: Default::default(),
    };
    let areas = runner::area_routes(root, org, project, &runner::named_areas(step.actions.iter()));
    let mut in_run = runner::InRun {
        cancel: Some(cancel),
        stop_before_each_action: true,
        areas: Some(&areas),
        ..Default::default()
    };
    let area = runner::AreaRoute::Unknown(runner::NO_AREA_IN_RUN);
    runner::run_step_in_run(d, root, org, project, &step, timing, current, lease, None, area, &mut in_run)
        .await
        .unwrap_or_else(|why| vec![ActionOutcome::failed(why)])
}

/// Puts every create the capture holds an id for on the test-made list, and
/// says whether the one the setup returns is on it, and whether another may
/// be missing from it (no id captured, or the list not written). A save's answer can
/// land just after the click that sent it, so a browser that captures is
/// given a short while, a stopped one too.
#[allow(clippy::too_many_arguments)]
async fn list_captured<D: Driver>(
    d: &mut D,
    root: &Path,
    env: &crate::environments::Environment,
    case_id: i32,
    saved: &SavedSetup,
    values: &BTreeMap<String, String>,
    floor_ms: u64,
    timing: &Timing,
    cancel: &AtomicBool,
) -> (bool, bool) {
    let mut deadline = Instant::now() + Duration::from_millis(timing.expect_ms);
    let mut stopping = false;
    let ids = loop {
        let Some(capture) = d.capture() else { break Vec::new() };
        let ids = setup_run::ids_of_built(&capture.list(0, usize::MAX).0, floor_ms, &saved.creates);
        if ids.iter().all(Option::is_some) || Instant::now() >= deadline {
            break ids;
        }
        // The save may already be on its way: a stop only shortens the wait.
        if !stopping && cancel.load(Ordering::SeqCst) {
            stopping = true;
            deadline = deadline.min(Instant::now() + STOPPED_SAVE_WAIT);
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    };
    let returned = ids.get(saved.returns).is_some_and(Option::is_some);
    let without = saved.creates.len() - ids.iter().flatten().count();
    if without > 0 {
        applog::warn(format!("Auto Test setup {}: no save answered an id for {without} of its creates", saved.name));
    }
    let other_without =
        (0..saved.creates.len()).any(|i| i != saved.returns && !ids.get(i).is_some_and(Option::is_some));
    let made: Vec<(String, String, String)> = saved
        .creates
        .iter()
        .zip(ids)
        .filter_map(|(c, id)| Some((c.kind.clone(), id?, setup_run::filled(&c.name, values))))
        .collect();
    let others = made.len() > usize::from(returned);
    match list_made(root, env, case_id, made) {
        Ok(()) => (returned, other_without),
        Err(()) => (false, other_without || others),
    }
}

/// Records what a build made, as (kind, id, name), for Clean up.
pub(super) fn list_made(
    root: &Path,
    env: &crate::environments::Environment,
    case_id: i32,
    made: Vec<(String, String, String)>,
) -> Result<(), ()> {
    let created_at = applog::iso_stamp();
    let run_id = super::store::new_run_id();
    let entries: Vec<TestMade> = made
        .into_iter()
        .map(|(kind, id, name)| TestMade {
            environment: env.id.clone(),
            kind,
            id,
            name,
            created_at: created_at.clone(),
            fixture: super::cleanup::SETUP_MADE.to_string(),
            run_id: run_id.clone(),
            case_id: Some(case_id),
            status: test_made::PRESENT.to_string(),
        })
        .collect();
    test_made::record(root, &entries).map_err(|e| {
        applog::warn(format!("Auto Test: what a build made could not be put on the Clean up list: {e}"));
    })
}
