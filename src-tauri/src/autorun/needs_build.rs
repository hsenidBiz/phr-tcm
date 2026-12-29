//! A case whose needed record is missing has it built before it signs in.
//!
//! `ready_case` is what a run does in front of a case: its preconditions,
//! then each needed record's find rule (`needs_records::look`). A record
//! that is there is kept for the steps' `{{record...}}` placeholders. One
//! that is not is built, once per setup per run, in a browser of its own:
//! the saved setup's account signs in, its actions go through the same
//! sign-in and step runner a case uses, what they made is put on the
//! test-made list, the browser closes, the account is let go, and the find
//! rule is asked again. That answer decides.
//!
//! Only a find rule that ran and found nothing starts a build, and only on a
//! test environment. A failed build is remembered (`RunMemory`): every later
//! case that needs it is Blocked with the same sentence. A stop is not a
//! failure and is not remembered.
//!
//! No sentence, log line or test-made entry here carries SQL, a server name,
//! an address, a login, a password or a step's values.

use super::kept_browser::{close_kept, KeptBrowser};
use super::lease::{Held, Holder};
use super::needs_records::{self, Build, Need, NeedsOutcome, RecordValues, RunMemory, Via};
use super::preconditions::{PreconditionCheck, PreconditionDb};
use super::replay::Browsers;
use super::setups::{self, SavedSetup, SetupFile};
use super::test_made::{self, TestMade};
use super::{components, nav, runner, setup, setup_find, setup_run, signin, CaseScript, NeededRecord, StepScript};
use crate::api_templates::gate::StageDb;
use crate::applog;
use crate::browser::actions::Action;
use crate::browser::cdp::Driver;
use crate::browser::timing::Timing;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Whether the run itself may build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MayBuild {
    Yes,
    /// Why not, added to the sentence of a record that is missing.
    No(&'static str),
}

pub const NOT_A_TEST_ENVIRONMENT: &str = "it is built only on an environment marked as a test environment";
pub const MUST_NOT_SAVE: &str = "this case must not save, so nothing was built";

/// The Blocked sentence of a case whose build a stop ended. A run that was
/// stopped treats the case as not run.
pub const STOPPED: &str = "the run was stopped while a record was being built";

/// Added to a fixed `preconditions` value that is not met.
const CANNOT_BUILD_A_VALUE: &str =
    ". A new record gets a new id, so this value cannot be built: give the script a setup";

/// How long between looks for a stop while waiting for an account.
const STOP_POLL: Duration = Duration::from_millis(100);

/// Given the account key just before the build signs in: the watched browser
/// lets go of it.
pub trait MakeWay {
    fn make_way(&mut self, key: String) -> impl Future<Output = ()>;
}

impl<F: FnMut(String) -> Fut, Fut: Future<Output = ()>> MakeWay for F {
    fn make_way(&mut self, key: String) -> impl Future<Output = ()> {
        self(key)
    }
}

/// What a case starts with: the check, and the records its steps may name.
pub struct Ready {
    pub check: PreconditionCheck,
    pub records: RecordValues,
}

/// A script's preconditions, then its needed records, building each missing
/// one where the run may (see the module's notes). `kept` is a browser the
/// case before left open: it is closed before a build, so its account is
/// free. `run_account` is the account the run signs cases in as.
#[allow(clippy::too_many_arguments)]
pub async fn ready_case<B: Browsers, D: StageDb, W: MakeWay>(
    browsers: &mut B,
    mut kept: Option<&mut Option<KeptBrowser<B::D>>>,
    db: &PreconditionDb<D>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    run_account: Option<&str>,
    may: MayBuild,
    memory: &RunMemory,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut W,
) -> Ready {
    let mut check = super::preconditions::check_case(db, root, org, project, &script.preconditions).await;
    let mut records = RecordValues::default();
    if let Some(said) = &mut check.blocked {
        if said.starts_with("precondition not met:") {
            said.push_str(CANNOT_BUILD_A_VALUE);
        }
        return Ready { check, records };
    }
    let block = |mut check: PreconditionCheck, records, why: String| {
        check.blocked = Some(why);
        Ready { check, records }
    };
    let db = match db {
        PreconditionDb::ReadingOff => {
            if let Some(name) = setup::record_used(&script.steps) {
                let why = format!(
                    "the case uses the record of setup \"{name}\", and records cannot be looked for while Database Access is off"
                );
                return block(check, records, why);
            }
            if !script.needs_records.is_empty() {
                check.notice = Some(match check.notice.take() {
                    Some(said) => format!("{said}; {}", needs_records::NOT_CHECKED),
                    None => needs_records::NOT_CHECKED.to_string(),
                });
            }
            return Ready { check, records };
        }
        _ if script.needs_records.is_empty() => return Ready { check, records },
        PreconditionDb::Missing(why) => {
            // The sentence for no database talks about preconditions.
            let said = if why == super::preconditions::NEED_DB { needs_records::NEED_DB.to_string() } else { why.clone() };
            return block(check, records, said);
        }
        PreconditionDb::Ready(db) => db,
    };
    if memory.is_unanswered() {
        return block(check, records, needs_records::DID_NOT_ANSWER.to_string());
    }
    let file = match setups::load_setups(root, org, project) {
        Ok(f) => f,
        Err(why) => return block(check, records, format!("needs_records could not be checked: {why}")),
    };
    let environment = crate::environments::active(root).ok();
    let prefix = environment
        .as_ref()
        .map_or_else(crate::environments::default_test_prefix, |e| e.test_prefix.clone());
    let rows = Via(db);
    for needed in &script.needs_records {
        let found = match needs_records::look(&rows, needed, &file, &prefix).await {
            Need::Found(found) => {
                records.insert(&needed.setup, found);
                continue;
            }
            Need::Stop(outcome) => return block(check, records, said_of(outcome, memory)),
            Need::NotThere => setups::find_setup(&file, &needed.setup),
        };
        // `look` answers `NotThere` only for a setup it found.
        let Some(saved) = found else {
            return block(check, records, needs_records::not_there(needed, needed.setup.trim()));
        };
        let key = nav::module_key(&saved.name);
        match memory.build_of(&key) {
            Some(Build::Built) => {
                let why = format!(
                    "the case needs {} (setup \"{}\"), which this run built and which is no longer there",
                    needed.why.trim(),
                    saved.name
                );
                return block(check, records, why);
            }
            Some(Build::Failed(why)) => return block(check, records, why),
            None => {}
        }
        let refused = match (may, &environment) {
            (MayBuild::No(why), _) => Some(why),
            (_, Some(e)) if !e.test_environment => Some(NOT_A_TEST_ENVIRONMENT),
            (_, None) => Some(NOT_A_TEST_ENVIRONMENT),
            _ if script.no_save => Some(MUST_NOT_SAVE),
            _ => None,
        };
        let (None, Some(env)) = (refused, &environment) else {
            let why = refused.unwrap_or(NOT_A_TEST_ENVIRONMENT);
            return block(check, records, format!("{}; {why}", needs_records::not_there(needed, &saved.name)));
        };
        if cancel.load(Ordering::SeqCst) {
            return block(check, records, STOPPED.to_string());
        }
        applog::info(format!(
            "Auto Test setup {}: building the record case {} needs",
            saved.name, script.case_id
        ));
        // Boxed: the sign-in and the step runner are large futures.
        let built = Box::pin(build(
            browsers,
            kept.as_deref_mut(),
            root,
            org,
            project,
            script,
            run_account,
            saved,
            env,
            timing,
            cancel,
            way,
        ))
        .await;
        // A stop is nobody's failure: nothing about it is remembered.
        if cancel.load(Ordering::SeqCst) {
            return block(check, records, STOPPED.to_string());
        }
        let outcome = match built {
            Ok(listed) => look_again(&rows, needed, &file, saved, &prefix, memory).await.map(|found| (found, listed)),
            Err(why) => Err(why),
        };
        match outcome {
            Ok((found, listed)) => {
                // The save's answer held no id in the capture: the find rule
                // gave one, so what was built is still listed for Clean up.
                if let (false, Some(id), Some(create)) = (listed, &found.id, saved.creates.get(saved.returns)) {
                    if setup_find::starts_with_prefix(&found.name, &prefix) {
                        list_made(root, env, script.case_id, vec![(create.kind.clone(), id.clone(), found.name.clone())]);
                    }
                }
                records.insert(&needed.setup, found);
                check.built.push(saved.name.clone());
                memory.note_build(key, Build::Built);
                applog::info(format!("Auto Test setup {}: built the record", saved.name));
            }
            Err(why) => {
                applog::warn(format!("Auto Test setup {}: {why}", saved.name));
                memory.note_build(key, Build::Failed(why.clone()));
                return block(check, records, why);
            }
        }
    }
    Ready { check, records }
}

/// The sentence of a find rule that could not run.
fn said_of(outcome: NeedsOutcome, memory: &RunMemory) -> String {
    match outcome {
        NeedsOutcome::Unanswered(why) => {
            memory.note_unanswered();
            why
        }
        NeedsOutcome::Missing(why) | NeedsOutcome::NotChecked(why) => why,
        NeedsOutcome::Met => String::new(),
    }
}

/// The find rule asked again, after a build that ran: it decides.
async fn look_again<S: setup_find::RowSource>(
    rows: &S,
    needed: &NeededRecord,
    file: &SetupFile,
    saved: &SavedSetup,
    prefix: &str,
    memory: &RunMemory,
) -> Result<setup_find::FoundRecord, String> {
    match needs_records::look(rows, needed, file, prefix).await {
        Need::Found(found) => Ok(found),
        Need::NotThere => Err(could_not(format!("setup \"{}\" ran, but its record is still not there", saved.name))),
        Need::Stop(outcome) => Err(could_not(said_of(outcome, memory))),
    }
}

fn could_not(why: impl std::fmt::Display) -> String {
    format!("the record could not be built: {why}")
}

async fn stop_asked(cancel: &AtomicBool) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(STOP_POLL).await;
    }
}

/// Builds `saved`'s record: everything that can refuse first, then a browser
/// of its own, closed and its account let go before this returns, however it
/// ends. `Ok` says whether the record the setup returns was listed from the
/// save's own answer.
#[allow(clippy::too_many_arguments)]
async fn build<B: Browsers, W: MakeWay>(
    browsers: &mut B,
    kept: Option<&mut Option<KeptBrowser<B::D>>>,
    root: &Path,
    org: &str,
    project: &str,
    script: &CaseScript,
    run_account: Option<&str>,
    saved: &SavedSetup,
    env: &crate::environments::Environment,
    timing: &Timing,
    cancel: &AtomicBool,
    way: &mut W,
) -> Result<bool, String> {
    let name = &saved.name;
    let now = super::sessions::now_ms();
    let values = setup_run::values_for(saved, &Map::new(), &env.test_prefix, now).map_err(|problems| {
        // A run gives no values, so only a unique input has one.
        match saved.inputs.iter().find(|i| !i.unique) {
            Some(input) => could_not(format!("{name} needs a value for {}", input.name)),
            None => could_not(problems.join(" ")),
        }
    })?;
    setup_run::recheck_actions(root, org, project, saved, &env.test_prefix).map_err(|why| {
        // A refusal that would name an address is left out.
        let why = why.trim().trim_end_matches('.');
        let why = if why.contains("://") { String::new() } else { format!(": {why}") };
        could_not(format!("setup \"{name}\" needs saving again{why}"))
    })?;
    if let Some(area) = saved.area.as_deref() {
        if !nav::load_nav(root, org, project).is_ok_and(|n| nav::find_area(&n, area).is_some()) {
            return Err(could_not(nav::unrecorded_area(area)));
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
    let actions = components::expand(&component, &given)
        .map_err(|_| could_not(format!("setup \"{name}\" needs saving again: its values could not be put in")))?;
    let account = [saved.account.as_deref(), run_account, script.account.as_deref()]
        .into_iter()
        .flatten()
        .find(|a| !a.trim().is_empty())
        .ok_or_else(|| could_not(format!("setup \"{name}\" has no account to sign in as")))?
        .to_string();

    if let Some(kept) = kept {
        close_kept(browsers, kept).await;
    }
    way.make_way(account.clone()).await;
    let mut lease = Held::new(Holder::Case { run: String::new() }, timing.lease_wait());
    let held = tokio::select! {
        held = lease.hold(root, &account) => held,
        () = stop_asked(cancel) => return Err(STOPPED.to_string()),
    };
    held.map_err(could_not)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(STOPPED.to_string());
    }
    let mut d = browsers.open().await.map_err(|why| could_not(format!("the browser did not open: {why}")))?;
    d.start_capture();
    let mut listed = false;
    let ran = Box::pin(run_actions(
        &mut d, root, org, project, script, saved, env, &account, actions, &values, &mut lease, timing, cancel,
        &mut listed,
    ))
    .await;
    browsers.close(d).await;
    drop(lease);
    ran?;
    if let Err(why) = setups::stamp_used(root, org, project, name, now) {
        applog::warn(format!("Auto Test setup {name}: its use could not be noted: {why}"));
    }
    // A record outside the test prefix is never a good build, whatever the
    // setups file said it would make.
    let off_prefix = saved.creates.iter().any(|c| {
        let made = setup_run::filled(&c.name, &values);
        !made.trim().is_empty() && !setup_find::starts_with_prefix(&made, &env.test_prefix)
    });
    if off_prefix {
        return Err(could_not(format!("what setup \"{name}\" made is not named with the test prefix")));
    }
    Ok(listed)
}

/// In the build's browser: the sign-in, then the trip and the setup's
/// actions, then what they made goes on the test-made list - however far
/// they got. `listed` is set when the record the setup returns was in the
/// capture.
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
    actions: Vec<Action>,
    values: &BTreeMap<String, String>,
    lease: &mut Held,
    timing: &Timing,
    cancel: &AtomicBool,
    listed: &mut bool,
) -> Result<(), String> {
    let name = &saved.name;
    let no_sign_in = || could_not(format!("setup \"{name}\" could not sign in as {account}"));
    if cancel.load(Ordering::SeqCst) {
        return Err(STOPPED.to_string());
    }
    let (recipe, who) = signin::prepare(root, org, project, account).map_err(|_| no_sign_in())?;
    let signed = signin::sign_in_in_stoppable(d, root, &recipe, &who, timing, &lease.browser_words(), Some(cancel)).await;
    if cancel.load(Ordering::SeqCst) {
        return Err(STOPPED.to_string());
    }
    if !signed.ok {
        return Err(no_sign_in());
    }

    let trip = saved.area.clone().map(|area| Action::ReturnToArea { area: Some(area) });
    if trip.is_none() && !crate::ai_bridge::went_home(d, root, org, project, timing).await {
        return Err(could_not("the browser could not go to the home page"));
    }
    // How many actions stand in front of the setup's own.
    let ahead = usize::from(trip.is_some());
    let step = StepScript {
        step_number: 1,
        actions: trip.into_iter().chain(actions).collect(),
        unchecked: Default::default(),
        cleanup: false,
        because: Vec::new(),
        by_auto_run: Default::default(),
    };
    let areas = runner::area_routes(root, org, project, &runner::named_areas(step.actions.iter()));
    let floor = super::sessions::now_ms();
    let mut in_run = runner::InRun {
        cancel: Some(cancel),
        stop_before_each_action: true,
        areas: Some(&areas),
        ..Default::default()
    };
    let mut current = Some(account.to_string());
    let area = runner::AreaRoute::Unknown(runner::NO_AREA_IN_RUN);
    let outcomes =
        runner::run_step_in_run(d, root, org, project, &step, timing, &mut current, lease, None, area, &mut in_run).await;

    *listed = list_captured(d, root, env, script.case_id, saved, values, floor, timing, cancel).await;

    let outcomes = outcomes.map_err(|_| could_not(format!("setup \"{name}\" could not run its actions")))?;
    match outcomes.iter().position(|o| !o.ok) {
        None => Ok(()),
        Some(at) if at < ahead => {
            Err(could_not(format!("the browser could not reach the area of setup \"{name}\"")))
        }
        Some(at) => Err(could_not(format!(
            "setup \"{name}\" stopped at action {} ({})",
            at - ahead + 1,
            step.actions.get(at).map(Action::kind).unwrap_or_default()
        ))),
    }
}

/// Puts every create the capture holds an id for on the test-made list, and
/// says whether the one the setup returns was among them. A save's answer can
/// land just after the click that sent it, so a browser that captures is
/// given a short while.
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
) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timing.expect_ms);
    let ids = loop {
        let Some(capture) = d.capture() else { return false };
        let ids = setup_run::ids_of_built(&capture.list(0, usize::MAX).0, floor_ms, &saved.creates);
        if ids.iter().all(Option::is_some) || cancel.load(Ordering::SeqCst) || Instant::now() >= deadline {
            break ids;
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    };
    let returned = ids.get(saved.returns).is_some_and(Option::is_some);
    let made = saved
        .creates
        .iter()
        .zip(ids)
        .filter_map(|(c, id)| Some((c.kind.clone(), id?, setup_run::filled(&c.name, values))))
        .collect();
    list_made(root, env, case_id, made);
    returned
}

/// Records what a build made, as (kind, id, name), for Clean up.
fn list_made(root: &Path, env: &crate::environments::Environment, case_id: i32, made: Vec<(String, String, String)>) {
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
    if let Err(e) = test_made::record(root, &entries) {
        applog::warn(format!("Auto Test: what a build made could not be put on the Clean up list: {e}"));
    }
}
