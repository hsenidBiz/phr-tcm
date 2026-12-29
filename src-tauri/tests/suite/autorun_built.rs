//! The three starts of a case (unattended, watched, replay to a step) build
//! its missing data, hand the steps the record, and say what they built.
//! The project, database and browsers are `autorun_needs_build`'s.

use crate::autorun_needs_build::{
    actions, app, db, found_rows, project, save_setups, setup, typed, Fake, Seq, BUILDER, EMPTY, ORG, PROJECT, RUNNER,
};
use crate::common::{quick, stateful_app, ScriptedDriver};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use v2_lib::autorun::case_start::{Built, Preparing};
use v2_lib::autorun::lease::Held;
use v2_lib::autorun::needs_build::MUST_NOT_SAVE;
use v2_lib::autorun::preconditions::{PreconditionCheck, PreconditionDb};
use v2_lib::autorun::replay::{run_cases_checked, Browsers, CaseToRun, STOPPED_BEFORE_FINISHED};
use v2_lib::autorun::replay_to::{replay_to_checked, ReplayEnd, ReplayRequest, ReplayState};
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

#[tokio::test]
async fn an_unattended_case_that_must_not_save_builds_nothing() {
    let dir = project();
    save(dir.path(), &case(7, json!({ "no_save": true })));
    let mut b = Fake::none();
    let got = run_plain(dir.path(), &mut b, &db(&[EMPTY]), &[7], false).await;
    assert_eq!(got[0].proposed, "Blocked");
    assert!(got[0].reason.ends_with(MUST_NOT_SAVE), "{}", got[0].reason);
    assert_eq!(b.opened, 0);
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
        ReplayEnd::Blocked(why) => assert!(why.ends_with(MUST_NOT_SAVE), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(build.opened, 0);
}

// ---- watched ----------------------------------------------------------------

async fn watched(root: &Path, b: &mut Fake, database: PreconditionDb<Seq>) -> PreconditionCheck {
    supervised_setup(
        b,
        || database,
        root,
        ORG,
        PROJECT,
        7,
        &quick(),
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

#[test]
fn no_environment_switch_while_a_watched_start_prepares() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let preparing = Preparing::begin();
    assert_eq!(refuse_switch(false), Err(SWITCH_BUSY.to_string()));
    drop(preparing);
    assert_eq!(refuse_switch(false), Ok(()));
    let command = crate::mcp_source::folder_text("commands/autorun", &["rs"]);
    let body = &command[command.find("pub async fn auto_run_check_preconditions").unwrap()..];
    let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{what}"));
    assert!(at("Preparing::begin()") < at("drop(slot)"), "the hold is taken under the slot's lock");
}

#[test]
fn a_refused_replay_never_carries_what_another_replay_built() {
    use v2_lib::autorun::replay_to::{ReplayAnswer, ReplayEnd};
    let names = vec!["Rating scale".to_string()];
    let refused = ReplayAnswer::with_tabs(ReplayEnd::Refused("busy".into()), vec![], None);
    assert!(refused.with_built(names.clone()).built.is_empty());
    let blocked = ReplayAnswer::with_tabs(ReplayEnd::Blocked("no".into()), vec![], None);
    assert_eq!(blocked.with_built(names.clone()).built, names);
}
