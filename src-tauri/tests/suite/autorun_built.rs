//! The three starts of a case (unattended, watched, replay to a step) build
//! its missing data, hand the steps the record, and say what they built.
//! The project, database and browsers are `autorun_needs_build`'s.

use crate::autorun_needs_build::{
    actions, app, db, db_of, found_rows, project, row, save_setups, setup, typed, Fake, Seq, BUILDER, EMPTY, ORG,
    PROJECT, RUNNER,
};
use crate::common::{quick, stateful_app, ScriptedDriver};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::Notify;
use v2_lib::api_templates::gate::StageDb;
use v2_lib::autorun::case_start::{Built, Preparing, STILL_PREPARING};
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::network::{Network, WaitEnd};
use v2_lib::autorun::plan::Pause;
use v2_lib::autorun::preconditions::{PreconditionCheck, PreconditionDb};
use v2_lib::autorun::replay::{run_cases_checked, run_cases_planned, ResetGate, Browsers, CaseToRun, STOPPED_BEFORE_FINISHED};
use v2_lib::autorun::replay_to::{replay_to_checked, ReplayAnswer, ReplayEnd, ReplayRequest, ReplayState};
use v2_lib::autorun::{setup as case_setup, store, CaseRecord, CaseScript, LocalRun};
use v2_lib::commands::autorun::supervised_setup;
use v2_lib::commands::environments::{refuse_switch, SWITCH_BUSY};

const NAME: &str = "Rating scale";

fn fill_id() -> Value {
    json!({ "kind": "fill", "selector": { "css": "#name" }, "value": "{{record.Rating scale.id}}" })
}

fn case(case_id: i32, extra: Value) -> CaseScript {
    let mut v = json!({
        "case_id": case_id, "title": format!("case {case_id}"),
        "needs_records": [{ "setup": NAME, "why": "the AUTOTEST rating scale" }],
        "steps": [{ "step_number": 1, "actions": [fill_id()] }]
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

fn save(root: &Path, script: &CaseScript) {
    store::save_script(root, script).unwrap();
}

fn new_run() -> LocalRun {
    LocalRun {
        video_unavailable: false,
        changed_cases: vec![],
        suite: None,
        id: "run-built".into(),
        pbi_id: 42,
        started_at: "1700000000000".into(),
        cases: vec![],
        mode: "unattended".into(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    }
}

async fn run<B: Browsers>(root: &Path, b: &mut B, db: &PreconditionDb<Seq>, ids: &[i32], retry: bool, cancel: &AtomicBool) -> Vec<CaseRecord> {
    let mut run = new_run();
    let cases: Vec<CaseToRun> =
        ids.iter().map(|id| CaseToRun { case_id: *id, title: format!("case {id}"), module: None }).collect();
    run_cases_checked(b, root, ORG, PROJECT, &mut run, &cases, Some(RUNNER), retry, &quick(), cancel, db, &mut |_| {})
        .await
        .unwrap();
    run.cases
}

async fn run_plain(root: &Path, b: &mut Fake, db: &PreconditionDb<Seq>, ids: &[i32], retry: bool) -> Vec<CaseRecord> {
    run(root, b, db, ids, retry, &AtomicBool::new(false)).await
}

fn asked(db: &PreconditionDb<Seq>) -> usize {
    match db {
        PreconditionDb::Ready(s) => s.asked.load(Ordering::SeqCst),
        _ => 0,
    }
}

/// An app whose Save button is not there: the setup's second action fails.
fn broken_save() -> ScriptedDriver {
    stateful_app(false, Some("#save")).0
}

fn was_typed(d: &ScriptedDriver, what: &str) -> bool {
    typed(d).iter().any(|t| t == what)
}

#[test]
fn what_was_built_is_the_records_then_the_fixtures_each_once() {
    let mut built = Built::default();
    built.add_fixtures(&["F".into()]);
    built.add_records(&["S".into()]);
    built.add_records(&["S".into(), "T".into()]);
    built.add_fixtures(&["F".into()]);
    assert_eq!(built.names(), ["S", "T", "F"]);
}

#[test]
fn a_record_saved_before_the_field_reads_and_an_empty_list_is_not_written() {
    let old = json!({ "case_id": 1, "title": "t", "verdict": "", "note": "", "steps": [] });
    let record: CaseRecord = serde_json::from_value(old).unwrap();
    assert!(record.built.is_empty());
    assert!(serde_json::to_value(&record).unwrap().get("built").is_none());
    let new = json!({ "case_id": 1, "title": "t", "verdict": "", "note": "", "steps": [], "built": [NAME] });
    let record: CaseRecord = serde_json::from_value(new).unwrap();
    assert_eq!(record.built, [NAME]);
}

// ---- unattended -------------------------------------------------------------

#[tokio::test]
async fn an_unattended_case_with_its_record_there_types_its_id_and_builds_nothing() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let mut b = Fake::with(vec![app()]);
    let got = run_plain(dir.path(), &mut b, &db(&[&found_rows()]), &[7], false).await;
    assert!(got[0].built.is_empty(), "{:?}", got[0]);
    assert_eq!(b.opened, 1);
    assert!(was_typed(&b.closed[0], "12"), "{:?}", typed(&b.closed[0]));
}

#[tokio::test]
async fn two_unattended_cases_share_one_build_and_only_the_first_says_so() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    save(dir.path(), &case(8, json!({})));
    let mut b = Fake::with(vec![app(), app(), app()]);
    let got = run_plain(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &[7, 8], false).await;
    assert_eq!(got[0].built, [NAME], "{:?}", got[0]);
    assert!(got[1].built.is_empty(), "{:?}", got[1]);
    assert_eq!(b.opened, 3, "one build and two cases");
    for d in &b.closed[1..] {
        assert!(was_typed(d, "12"), "{:?}", typed(d));
    }
}

#[tokio::test]
async fn an_unattended_build_that_fails_blocks_its_cases_and_is_not_tried_again() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    save(dir.path(), &case(8, json!({})));
    let mut b = Fake::with(vec![broken_save()]);
    let got = run_plain(dir.path(), &mut b, &db(&[EMPTY]), &[7, 8], false).await;
    for record in &got {
        assert_eq!(record.proposed, "Blocked", "{record:?}");
        assert!(record.reason.starts_with("the record could not be built: "), "{}", record.reason);
        assert!(record.built.is_empty());
    }
    assert_eq!(b.opened, 1);
}

#[tokio::test]
async fn a_case_blocked_on_its_second_record_still_says_what_was_built() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(root, &[setup(NAME, Some(BUILDER), actions()), setup("Grade band", Some(BUILDER), actions())]);
    let needs = json!({ "needs_records": [{ "setup": NAME, "why": "a" }, { "setup": "Grade band", "why": "b" }] });
    save(root, &case(7, needs));
    let mut b = Fake::with(vec![app(), broken_save()]);
    let got = run_plain(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows(), EMPTY]), &[7], false).await;
    assert_eq!(got[0].proposed, "Blocked", "{:?}", got[0]);
    assert_eq!(got[0].built, [NAME]);
}

// ---- a case that must not save -----------------------------------------------

/// The case's own step: it types the built record's id, then presses Save.
fn fills_and_saves() -> Value {
    json!({ "no_save": true, "steps": [{ "step_number": 1, "actions": [
        fill_id(), { "kind": "click", "selector": { "css": "#save" } }
    ] }] })
}

/// `app`, whose page sends a save at the first click after `typed_first` has
/// been typed. Only a guarded browser stops it.
fn app_that_saves_after(typed_first: &'static str) -> ScriptedDriver {
    let mut d = app();
    let mut armed = false;
    d.saves_when.push((
        Box::new(move |method, params| {
            armed |= method == "Input.insertText" && params["text"] == typed_first;
            armed && method == "Input.dispatchMouseEvent"
        }),
        "POST".into(),
        "https://hr.example.internal/hr/scale/save".into(),
    ));
    d
}

/// The build's browser: its own Save click sends the save.
fn building_app() -> ScriptedDriver {
    app_that_saves_after("AUTOTEST Rating")
}

/// Not guarded at any moment, so the save its click sent went through.
fn assert_built_unguarded(d: &ScriptedDriver) {
    assert!(d.calls_to("Fetch.enable").is_empty(), "the build was guarded: {:?}", d.methods());
    assert!(d.saves_stopped.is_empty(), "{:?}", d.saves_stopped);
    assert!(!d.calls_to("Input.insertText").is_empty(), "the build ran");
}

/// Guarded before its first page, and its save stopped.
fn assert_case_guarded_and_stopped(d: &ScriptedDriver) {
    let methods = d.methods();
    let at = |what: &str| methods.iter().position(|m| m == what);
    let guard = at("Fetch.enable").expect("the case was never guarded");
    for first in ["Page.navigate", "Input.insertText", "Input.dispatchMouseEvent"] {
        assert!(at(first).is_none_or(|i| guard < i), "{first} came before the guard: {methods:?}");
    }
    assert!(d.calls_to("Fetch.disable").is_empty(), "{methods:?}");
    assert_eq!(d.saves_stopped.len(), 1, "{:?}", d.saves_stopped);
}

/// Notes how many browsers had been closed as each one opened.
struct Watching {
    inner: Fake,
    closed_at_open: Vec<usize>,
}

impl Browsers for Watching {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<ScriptedDriver, String> {
        self.closed_at_open.push(self.inner.closed.len());
        self.inner.open().await
    }
    async fn close(&mut self, d: ScriptedDriver) {
        self.inner.close(d).await;
    }
}

#[tokio::test]
async fn an_unattended_case_that_must_not_save_has_its_record_built_and_is_still_stopped_from_saving() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, fills_and_saves()));
    let inner = Fake::with(vec![building_app(), app_that_saves_after("12")]);
    let mut b = Watching { inner, closed_at_open: vec![] };
    let got = run(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &[7], false, &AtomicBool::new(false)).await;
    assert_eq!(got[0].built, [NAME], "{:?}", got[0]);
    assert_eq!(got[0].proposed, "Failed", "{:?}", got[0]);
    let said = got[0].reason.strip_prefix("step 1: ").unwrap_or_default();
    assert!(v2_lib::browser::save_guard::is_blocked(said), "{}", got[0].reason);
    assert_eq!(b.closed_at_open, [0, 1], "the build's browser closes before the case's opens");
    assert_built_unguarded(&b.inner.closed[0]);
    assert_case_guarded_and_stopped(&b.inner.closed[1]);
}

#[tokio::test]
async fn a_guard_that_cannot_go_on_after_a_build_blocks_the_case() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, fills_and_saves()));
    let no_guard = ScriptedDriver::new(|method, _| match method {
        "Network.setBypassServiceWorker" => Err(v2_lib::browser::cdp::CdpError::Closed),
        _ => Ok(json!({})),
    });
    let mut b = Fake::with(vec![app(), no_guard]);
    let got = run_plain(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &[7], false).await;
    assert_eq!(got[0].proposed, "Blocked", "{:?}", got[0]);
    assert!(got[0].reason.starts_with(v2_lib::browser::save_guard::SETUP_FAILED), "{}", got[0].reason);
    assert_eq!(got[0].built, [NAME]);
    let case_browser = &b.closed[1];
    assert!(case_browser.calls_to("Page.navigate").is_empty(), "{:?}", case_browser.methods());
    assert!(typed(case_browser).is_empty());
}

#[tokio::test]
async fn a_transient_retry_keeps_the_record_and_builds_nothing_more() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let silent = ScriptedDriver::new(|method, _| match method {
        "Runtime.evaluate" => Err(v2_lib::browser::cdp::CdpError::Closed),
        _ => Ok(json!({})),
    });
    let mut b = Fake::with(vec![app(), silent, app()]);
    let db = db(&[EMPTY, EMPTY, &found_rows()]);
    let got = run_plain(dir.path(), &mut b, &db, &[7], true).await;
    assert!(got[0].retried.is_some(), "{:?}", got[0]);
    assert_eq!(got[0].built, [NAME]);
    assert_eq!(b.opened, 3);
    assert_eq!(asked(&db), 3, "the retry does not look again");
    assert!(was_typed(b.closed.last().unwrap(), "12"));
}

#[tokio::test]
async fn a_fresh_browser_retry_keeps_the_record_and_builds_nothing_more() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let check = json!({ "kind": "expect_visible", "selector": { "css": "#save" } });
    let fails = json!({ "kind": "click", "selector": { "css": "#broken" } });
    save(root, &case(7, json!({ "steps": [{ "step_number": 1, "actions": [fill_id(), check] }] })));
    save(root, &case(8, json!({ "steps": [{ "step_number": 1, "actions": [fill_id(), fails] }] })));
    let broken = || stateful_app(false, Some("#broken")).0;
    let mut b = Fake::with(vec![app(), broken(), broken()]);
    let got = run_plain(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &[7, 8], false).await;
    assert_eq!(got[0].built, [NAME]);
    assert_eq!(got[1].proposed, "Failed", "{:?}", got[1]);
    assert_eq!(b.opened, 3, "the build, case 7's browser (kept), and case 8's fresh one");
    assert!(was_typed(b.closed.last().unwrap(), "12"), "{:?}", typed(b.closed.last().unwrap()));
}

/// Stop is pressed as the build's browser opens.
struct StopOnOpen {
    inner: Fake,
    cancel: Arc<AtomicBool>,
}

impl Browsers for StopOnOpen {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<ScriptedDriver, String> {
        self.cancel.store(true, Ordering::SeqCst);
        self.inner.open().await
    }
    async fn close(&mut self, d: ScriptedDriver) {
        self.inner.close(d).await;
    }
}

#[tokio::test]
async fn a_stop_during_a_build_leaves_the_case_stopped_not_blocked() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let cancel = Arc::new(AtomicBool::new(false));
    let mut b = StopOnOpen { inner: Fake::with(vec![app()]), cancel: cancel.clone() };
    let got = run(dir.path(), &mut b, &db(&[EMPTY]), &[7], false, &cancel).await;
    assert_eq!((got[0].proposed.as_str(), got[0].reason.as_str()), ("", STOPPED_BEFORE_FINISHED), "{:?}", got[0]);
    assert!(got[0].steps.iter().all(|s| s.outcomes.iter().all(|o| o.detail == "not run: the run was stopped")));
    assert_eq!(b.inner.opened, 1, "the case's own browser never opens");
}

// ---- replay to a step -------------------------------------------------------

fn two_steps() -> Value {
    json!({ "account": RUNNER, "area": "Home", "steps": [
        { "step_number": 1, "actions": [fill_id()] },
        { "step_number": 2, "actions": [fill_id()] }
    ] })
}

/// `project` with the one module path a replay goes to before step 1.
fn replay_project(extra: Value) -> tempfile::TempDir {
    let dir = project();
    let nav: v2_lib::autorun::nav::NavFile =
        serde_json::from_value(json!({ "modules": [{ "module": "Home", "clicks": [{ "css": "#home" }], "arrived": "/", "recorded": "2026-12-29" }] })).unwrap();
    v2_lib::autorun::nav::save_nav(dir.path(), ORG, PROJECT, &nav).unwrap();
    let mut script = two_steps();
    for (k, val) in extra.as_object().unwrap() {
        script[k] = val.clone();
    }
    save(dir.path(), &case(7, script));
    dir
}

async fn replay(
    root: &Path,
    d: &mut ScriptedDriver,
    build: &mut Fake,
    database: PreconditionDb<Seq>,
    may_lift: bool,
    state: &ReplayState,
) -> ReplayEnd {
    let request = ReplayRequest { case_id: 7, step: 2, db_read_access: true };
    let (mut account, mut guarded) = (None, None);
    let mut held = Held::supervised();
    replay_to_checked(
        d, build, root, ORG, PROJECT, &request, &mut account, &mut held, &mut guarded, may_lift, &quick(), state,
        || database, |_, _| {},
    )
    .await
}

#[tokio::test]
async fn a_replay_builds_the_record_types_its_id_and_keeps_it_for_the_steps() {
    let _leases = crate::serial::account_leases();
    let dir = replay_project(json!({}));
    let root = dir.path();
    let (mut d, mut build, state) = (app(), Fake::with(vec![app()]), ReplayState::new());
    let end = replay(root, &mut d, &mut build, db(&[EMPTY, EMPTY, &found_rows()]), true, &state).await;
    assert!(matches!(end, ReplayEnd::Ready { .. }), "{end:?}");
    assert_eq!(state.built(), [NAME]);
    assert!(was_typed(&d, "12"), "{:?}", typed(&d));
    let script = store::load_script(root, 7).unwrap().unwrap();
    let step = case_setup::resolve_step(root, ORG, PROJECT, 7, &script.steps[1]).unwrap();
    assert_eq!(serde_json::to_value(&step).unwrap()["actions"][0]["value"], json!("12"));
    case_setup::forget(7);
    assert!(case_setup::resolve_step(root, ORG, PROJECT, 7, &script.steps[1]).is_err());
}

#[tokio::test]
async fn a_replay_whose_build_fails_is_blocked_and_keeps_nothing() {
    let _leases = crate::serial::account_leases();
    let dir = replay_project(json!({}));
    let (mut d, mut build, state) = (app(), Fake::with(vec![broken_save()]), ReplayState::new());
    let end = replay(dir.path(), &mut d, &mut build, db(&[EMPTY]), true, &state).await;
    match end {
        ReplayEnd::Blocked(why) => assert!(why.starts_with("the record could not be built: "), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(typed(&d).is_empty(), "nothing signed in");
}

#[tokio::test]
async fn a_guarded_replay_that_may_not_lift_the_guard_builds_nothing() {
    let dir = replay_project(json!({}));
    let (mut d, mut build, state) = (app(), Fake::none(), ReplayState::new());
    v2_lib::browser::cdp::Driver::call(&mut d, "Fetch.enable", json!({})).await.unwrap();
    let end = replay(dir.path(), &mut d, &mut build, db(&[EMPTY]), false, &state).await;
    match end {
        ReplayEnd::Blocked(why) => assert!(why.ends_with("; this browser must not save, so nothing was built"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(build.opened, 0);
}

#[tokio::test]
async fn a_replay_of_a_case_that_must_not_save_builds_and_is_still_stopped_from_saving() {
    let _leases = crate::serial::account_leases();
    let dir = replay_project(fills_and_saves());
    let (mut d, state) = (app_that_saves_after("12"), ReplayState::new());
    let mut build = Fake::with(vec![building_app()]);
    let end = replay(dir.path(), &mut d, &mut build, db(&[EMPTY, EMPTY, &found_rows()]), true, &state).await;
    assert_eq!(state.built(), [NAME]);
    match end {
        ReplayEnd::StoppedAt { step: 1, why, .. } => assert!(v2_lib::browser::save_guard::is_blocked(&why), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_built_unguarded(&build.closed[0]);
    assert_case_guarded_and_stopped(&d);
    case_setup::forget(7);
}

// ---- the watched sign-in ----------------------------------------------------

/// What `auto_run_sign_in` does to the browser for case 7: the guard the case
/// asks for, then, only if that worked, the sign-in.
async fn watched_sign_in(root: &Path, d: &mut ScriptedDriver) -> Result<(), String> {
    let mut guarded = None;
    v2_lib::commands::autorun::guard_for_case(d, &mut guarded, root, ORG, PROJECT, 7, true).await?;
    let (mut held, mut account) = (Held::supervised(), None);
    let out = v2_lib::autorun::signin::sign_in_leased(d, root, ORG, PROJECT, RUNNER, &mut held, &mut account, &quick()).await?;
    assert!(out.ok, "{out:?}");
    Ok(())
}

#[tokio::test]
async fn a_watched_case_that_must_not_save_is_guarded_before_its_sign_in() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({ "no_save": true })));
    let mut d = app();
    watched_sign_in(dir.path(), &mut d).await.unwrap();
    let methods = d.methods();
    let at = |what: &str| methods.iter().position(|m| m == what).unwrap_or_else(|| panic!("{what}: {methods:?}"));
    assert!(at("Fetch.enable") < at("Page.navigate"), "{methods:?}");
}

#[tokio::test]
async fn a_watched_case_that_may_save_is_not_guarded_at_its_sign_in() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let mut d = app();
    watched_sign_in(dir.path(), &mut d).await.unwrap();
    assert!(d.calls_to("Fetch.enable").is_empty(), "{:?}", d.methods());
}

#[tokio::test]
async fn a_watched_sign_in_whose_guard_cannot_go_on_signs_nobody_in() {
    let dir = project();
    save(dir.path(), &case(7, json!({ "no_save": true })));
    let mut d = ScriptedDriver::new(|method, _| match method {
        "Network.setBypassServiceWorker" => Err(v2_lib::browser::cdp::CdpError::Closed),
        _ => Ok(json!({})),
    });
    let why = watched_sign_in(dir.path(), &mut d).await.unwrap_err();
    assert!(why.starts_with(v2_lib::browser::save_guard::SETUP_FAILED), "{why}");
    assert!(d.calls_to("Page.navigate").is_empty() && typed(&d).is_empty());
}

/// The command takes an `AppHandle`, so its order is held in the source. A
/// discovery is refused before the guard: the person's sign-in may lift a
/// guard, and a mapping run's must stay on.
#[test]
fn the_sign_in_command_refuses_a_discovery_then_guards_then_signs_in() {
    let source = crate::mcp_source::folder_text("commands/autorun", &["rs"]).replace("\r\n", "\n");
    let body = &source[source.find("pub async fn auto_run_sign_in").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{what}"));
    let order = [
        "SESSION.lock().await",
        "crate::ai_bridge::refuse_while_discovering(&mut slot)?",
        "make_persons().await?",
        "guard_supervised(session, &root, &organization, &project, case_id, true).await?",
        "sign_in_leased(",
    ];
    for pair in order.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} comes after {}", pair[0], pair[1]);
    }
}

// ---- watched ----------------------------------------------------------------

async fn watched(root: &Path, b: &mut Fake, database: PreconditionDb<Seq>) -> PreconditionCheck {
    watched_stoppable(root, b, database, &AtomicBool::new(false)).await
}

async fn watched_stoppable<B: Browsers, D: StageDb>(
    root: &Path,
    b: &mut B,
    database: PreconditionDb<D>,
    cancel: &AtomicBool,
) -> PreconditionCheck {
    supervised_setup(
        b,
        || database,
        root,
        ORG,
        PROJECT,
        7,
        &quick(),
        cancel,
        v2_lib::api_templates::runner::RUN_LIMIT,
        &[],
    )
    .await
}

#[tokio::test]
async fn a_watched_start_builds_and_its_steps_resolve_the_record() {
    let _claims = crate::serial::autorun();
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save(root, &case(7, json!({})));
    let script = store::load_script(root, 7).unwrap().unwrap();
    let mut b = Fake::with(vec![app()]);
    let check = watched(root, &mut b, db(&[EMPTY, EMPTY, &found_rows()])).await;
    assert_eq!(check.blocked, None);
    assert_eq!(check.built, [NAME]);
    let step = case_setup::resolve_step(root, ORG, PROJECT, 7, &script.steps[0]).unwrap();
    assert_eq!(serde_json::to_value(&step).unwrap()["actions"][0]["value"], json!("12"));

    // A later start that is Blocked leaves no record behind.
    let check = watched(root, &mut Fake::with(vec![broken_save()]), db(&[EMPTY])).await;
    assert!(check.blocked.is_some());
    assert!(case_setup::resolve_step(root, ORG, PROJECT, 7, &script.steps[0]).is_err());
}

#[tokio::test]
async fn a_watched_start_builds_for_a_case_that_must_not_save_and_its_step_is_guarded() {
    let _claims = crate::serial::autorun();
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save(root, &case(7, fills_and_saves()));
    let mut b = Fake::with(vec![building_app()]);
    let check = watched(root, &mut b, db(&[EMPTY, EMPTY, &found_rows()])).await;
    assert_eq!(check.blocked, None);
    assert_eq!(check.built, [NAME]);
    assert_built_unguarded(&b.closed[0]);
    // The person's step puts the guard on, whatever was built.
    let mut d = app();
    let mut guarded = None;
    v2_lib::commands::autorun::guard_for_case(&mut d, &mut guarded, root, ORG, PROJECT, 7, true).await.unwrap();
    assert!(v2_lib::browser::cdp::Driver::is_guarding_saves(&d));
    assert_eq!(guarded, Some(7));
    case_setup::forget(7);
}

#[test]
fn no_environment_switch_while_a_watched_start_prepares() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let preparing = Preparing::begin().unwrap();
    assert_eq!(refuse_switch(false), Err(SWITCH_BUSY.to_string()));
    drop(preparing);
    assert_eq!(refuse_switch(false), Ok(()));
    let command = crate::mcp_source::folder_text("commands/autorun", &["rs"]);
    let body = &command[command.find("pub async fn auto_run_check_preconditions").unwrap()..];
    let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{what}"));
    assert!(at("Preparing::begin()") < at("drop(slot)"), "the hold is taken under the slot's lock");
}

// ---- refused, stopped, rerun ------------------------------------------------

#[tokio::test]
async fn a_replay_that_built_and_is_then_refused_still_names_it() {
    let _leases = crate::serial::account_leases();
    let dir = replay_project(json!({}));
    let root = dir.path();
    // The case's own account is in use: the replay is refused at its sign-in,
    // after the record was built as the setup's account.
    let mut elsewhere = Held::new(Holder::Setup, quick().lease_wait());
    elsewhere.hold(root, RUNNER).await.unwrap();
    let (mut d, mut build, state) = (app(), Fake::with(vec![app()]), ReplayState::new());
    let end = replay(root, &mut d, &mut build, db(&[EMPTY, EMPTY, &found_rows()]), true, &state).await;
    assert!(matches!(end, ReplayEnd::Refused(_)), "{end:?}");
    assert_eq!(state.built(), [NAME]);
    let answer = ReplayAnswer::with_tabs(end, vec![], None).with_built(state.built());
    assert_eq!(answer.built, [NAME]);
}

#[test]
fn a_replays_built_names_are_read_while_it_holds_its_claim() {
    let command = crate::mcp_source::folder_text("commands/autorun", &["rs"]);
    let body = &command[command.find("pub(crate) async fn replay_supervised").unwrap()..];
    assert!(body.contains("_one.built()"), "read under the claim");
    assert!(!command.contains("state(SlotNo::MAIN).built()"), "never read after the claim is let go");
}

#[tokio::test]
async fn a_stop_during_a_watched_build_is_a_stop_not_blocked() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let cancel = Arc::new(AtomicBool::new(false));
    let mut b = StopOnOpen { inner: Fake::with(vec![app()]), cancel: cancel.clone() };
    let check = watched_stoppable(dir.path(), &mut b, db(&[EMPTY]), &cancel).await;
    assert!(check.stopped, "{check:?}");
    assert_eq!((check.blocked, check.notice), (None, None));
    assert_eq!(b.inner.opened, 1);
}

/// Stop is pressed as the replay's build browser opens.
struct StopReplayOnOpen<'a> {
    inner: Fake,
    state: &'a ReplayState,
}

impl Browsers for StopReplayOnOpen<'_> {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<ScriptedDriver, String> {
        self.state.stop();
        self.inner.open().await
    }
    async fn close(&mut self, d: ScriptedDriver) {
        self.inner.close(d).await;
    }
}

#[tokio::test]
async fn a_stop_during_a_replay_build_stops_the_replay() {
    let _leases = crate::serial::account_leases();
    let dir = replay_project(json!({}));
    let (mut d, state) = (app(), ReplayState::new());
    let mut build = StopReplayOnOpen { inner: Fake::with(vec![app()]), state: &state };
    let request = ReplayRequest { case_id: 7, step: 2, db_read_access: true };
    let (mut account, mut guarded) = (None, None);
    let mut held = Held::supervised();
    let database = db(&[EMPTY]);
    let end = replay_to_checked(
        &mut d, &mut build, dir.path(), ORG, PROJECT, &request, &mut account, &mut held, &mut guarded, true,
        &quick(), &state, || database, |_, _| {},
    )
    .await;
    assert_eq!(end, ReplayEnd::Stopped { step: 1 });
    assert!(typed(&d).is_empty());
}

/// Stop is pressed as the build's browser closes, its record made.
struct StopOnClose {
    inner: Fake,
    cancel: Arc<AtomicBool>,
}

impl Browsers for StopOnClose {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<ScriptedDriver, String> {
        self.inner.open().await
    }
    async fn close(&mut self, d: ScriptedDriver) {
        self.cancel.store(true, Ordering::SeqCst);
        self.inner.close(d).await;
    }
}

#[tokio::test]
async fn a_stop_just_after_a_good_build_still_names_and_lists_what_was_built() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let cancel = Arc::new(AtomicBool::new(false));
    let mut b = StopOnClose { inner: Fake::with(vec![app()]), cancel: cancel.clone() };
    let got = run(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &[7], false, &cancel).await;
    assert_eq!(got[0].reason, STOPPED_BEFORE_FINISHED, "{:?}", got[0]);
    assert_eq!(got[0].built, [NAME]);
    assert_eq!(v2_lib::autorun::test_made::list(dir.path()).len(), 1);
}

/// A network that answers from a queue, and ends every wait the same way.
struct Gate {
    networks: VecDeque<Network>,
    wait: WaitEnd,
}

impl ResetGate for Gate {
    async fn wait(&mut self, _reset: &Pause, _remaining: &[i32], _cancel: &AtomicBool) -> bool {
        true
    }
    async fn network(&mut self) -> Network {
        self.networks.pop_front().unwrap_or(Network::Reachable)
    }
    async fn wait_for_network(&mut self, _before_case_id: i32, _cancel: &AtomicBool) -> WaitEnd {
        self.wait
    }
}

#[tokio::test]
async fn a_network_pause_keeps_what_was_built_for_the_case() {
    let _leases = crate::serial::account_leases();
    for (wait, opened) in [(WaitEnd::Resumed, 3), (WaitEnd::Stopped, 2)] {
        let dir = project();
        let fails = json!({ "kind": "click", "selector": { "css": "#broken" } });
        save(dir.path(), &case(7, json!({ "steps": [{ "step_number": 1, "actions": [fill_id(), fails] }] })));
        let broken = || stateful_app(false, Some("#broken")).0;
        let mut b = Fake::with(vec![app(), broken(), broken()]);
        let database = db(&[EMPTY, EMPTY, &found_rows()]);
        let mut gate = Gate { networks: [Network::Reachable, Network::Unreachable].into(), wait };
        let mut record = new_run();
        let cases = [CaseToRun { case_id: 7, title: "case 7".into(), module: None }];
        run_cases_planned(
            &mut b, dir.path(), ORG, PROJECT, &mut record, &cases, Some(RUNNER), false, &quick(),
            &AtomicBool::new(false), &database, &[], &mut gate, &mut |_| {},
        )
        .await
        .unwrap();
        assert_eq!(record.network_pauses.len(), 1, "{:?}", record.cases);
        assert_eq!(b.opened, opened, "{:?}", record.cases);
        assert_eq!(record.cases[0].built, [NAME], "{:?}", record.cases[0]);
    }
}

// ---- one start at a time ----------------------------------------------------

/// A database whose find rule answers only once it is let.
struct Slow {
    entered: Arc<Notify>,
    release: Arc<Notify>,
}

impl StageDb for Slow {
    fn label(&self) -> String {
        "slow".into()
    }
    async fn read(&self, _sql: &str) -> Result<bool, String> {
        Ok(false)
    }
    async fn select(&self, _sql: &str) -> Result<String, String> {
        self.entered.notify_one();
        self.release.notified().await;
        Ok(EMPTY.to_string())
    }
}

#[tokio::test]
async fn a_stopped_start_never_builds_and_the_next_waits_for_it() {
    let _claims = crate::serial::autorun();
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let (entered, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let slow = PreconditionDb::Ready(Slow { entered: entered.clone(), release: release.clone() });
    let first = Preparing::begin().unwrap();
    let mut b = Fake::none();
    let (check, ()) = tokio::join!(watched_stoppable(dir.path(), &mut b, slow, first.cancel()), async {
        entered.notified().await;
        case_setup::stop();
        assert_eq!(Preparing::begin().err().as_deref(), Some(STILL_PREPARING));
        release.notify_one();
    });
    assert!(check.stopped && check.blocked.is_none(), "{check:?}");
    assert_eq!(b.opened, 0, "nothing was built or signed in");
    drop(first);
    let next = Preparing::begin().unwrap();
    assert!(!next.cancel().load(Ordering::SeqCst), "a new start has its own stop");
}

// ---- a network that dropped --------------------------------------------------

/// Runs `ids` against a network that answers `networks` in turn (reachable
/// after that) and comes back from every wait.
async fn run_with_network(root: &Path, b: &mut Fake, db: &PreconditionDb<Seq>, ids: &[i32], networks: &[Network]) -> Vec<CaseRecord> {
    let mut gate = Gate { networks: networks.iter().copied().collect(), wait: WaitEnd::Resumed };
    let mut record = new_run();
    let cases: Vec<CaseToRun> =
        ids.iter().map(|id| CaseToRun { case_id: *id, title: format!("case {id}"), module: None }).collect();
    run_cases_planned(
        b, root, ORG, PROJECT, &mut record, &cases, Some(RUNNER), false, &quick(),
        &AtomicBool::new(false), db, &[], &mut gate, &mut |_| {},
    )
    .await
    .unwrap();
    record.cases
}

/// A sign-in that fails: none of the build's own actions started.
fn no_sign_in() -> ScriptedDriver {
    stateful_app(false, Some("#user")).0
}

#[tokio::test]
async fn a_build_the_network_stopped_before_its_actions_is_tried_again() {
    use Network::{Reachable, Unreachable};
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    save(dir.path(), &case(8, json!({})));
    let mut b = Fake::with(vec![no_sign_in(), app(), app(), app()]);
    let db = db(&[EMPTY, EMPTY, EMPTY, EMPTY, &found_rows()]);
    let got = run_with_network(dir.path(), &mut b, &db, &[7, 8], &[Reachable, Unreachable]).await;
    assert_eq!(got[0].built, [NAME], "{:?}", got[0]);
    assert!(was_typed(&b.closed[2], "12"), "{:?}", got[0]);
    assert_eq!(b.opened, 4);
}

#[tokio::test]
async fn a_wait_before_a_later_case_forgets_the_sign_in_that_failed() {
    use Network::{Reachable, Unreachable};
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    save(dir.path(), &case(8, json!({})));
    let mut b = Fake::with(vec![no_sign_in(), app(), app()]);
    let db = db(&[EMPTY, EMPTY, EMPTY, EMPTY, &found_rows()]);
    let got = run_with_network(dir.path(), &mut b, &db, &[7, 8], &[Reachable, Reachable, Unreachable]).await;
    assert_eq!(got[0].proposed, "Blocked", "{:?}", got[0]);
    assert_eq!(got[1].built, [NAME], "{:?}", got[1]);
}

#[tokio::test]
async fn a_build_that_had_started_is_still_not_tried_again_after_a_wait() {
    use Network::{Reachable, Unreachable};
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let mut b = Fake::with(vec![broken_save(), app(), app()]);
    let got = run_with_network(dir.path(), &mut b, &db(&[EMPTY]), &[7], &[Reachable, Unreachable]).await;
    assert_eq!(got[0].proposed, "Blocked", "{:?}", got[0]);
    assert!(got[0].reason.starts_with("the record could not be built: "), "{}", got[0].reason);
    assert_eq!(b.opened, 1);
}

#[tokio::test]
async fn a_database_the_network_silenced_is_asked_again_after_the_wait() {
    use Network::{Reachable, Unreachable};
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let mut b = Fake::with(vec![app()]);
    let db = db_of(vec![Err("TCP Provider: No connection could be made".into()), Ok(found_rows())]);
    let got = run_with_network(dir.path(), &mut b, &db, &[7], &[Reachable, Unreachable]).await;
    assert!(was_typed(b.closed.last().expect("the case ran"), "12"), "{:?}", got[0]);
}

// ---- an id that is no value --------------------------------------------------

#[tokio::test]
async fn an_empty_or_null_id_is_never_typed() {
    let _leases = crate::serial::account_leases();
    for found in [row("NULL", "AUTOTEST Rating"), row("null", "AUTOTEST Rating"), row(" ", "AUTOTEST Rating")] {
        let dir = project();
        save(dir.path(), &case(7, json!({})));
        let mut b = Fake::with(vec![app()]);
        let got = run_plain(dir.path(), &mut b, &db(&[&found]), &[7], false).await;
        assert_eq!(got[0].proposed, "Blocked", "{found}: {:?}", got[0]);
        assert_eq!(b.opened, 0, "{found}: nothing signs in");
    }
}

// ---- what is not on the Clean up list ----------------------------------------

#[tokio::test]
async fn a_case_says_what_was_built_and_not_listed() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    save(dir.path(), &case(7, json!({})));
    let other = row("77", "AUTOTEST Somebody else's");
    let mut b = Fake::with(vec![app(), app()]);
    let got = run_plain(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &other]), &[7], false).await;
    assert_eq!(got[0].not_listed, [NAME], "{:?}", got[0]);
    assert!(got[0].notice.is_none(), "not the Not checked label: {:?}", got[0]);

    // The watched start says it too.
    let mut b = Fake::with(vec![app()]);
    let check = watched(dir.path(), &mut b, db(&[EMPTY, EMPTY, &other])).await;
    assert_eq!(check.not_listed, [NAME], "{check:?}");
}
