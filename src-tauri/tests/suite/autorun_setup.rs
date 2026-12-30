//! Scripts that use fixtures (`autorun::setup`): the design doc's section
//! 2. A setup runs whenever its script runs - a run, a retry, a replay to a
//! step, a supervised start - and nothing has to approve it first.
//!
//! The setup's browser is the template runner's fake page
//! (`api_templates_runner::rig`); the case's own browser is a scripted one,
//! as in the replay tests. The fixture runs as `setupper`, an account no
//! other test leases, so the lease checks here need no lock of their own.

use crate::api_templates_runner::{answer, rig, App, Rig, ORG, PAGE, PROJECT, QUICK_PAUSES};
use crate::common::{self, account, quick, ScriptedDriver};
use v2_lib::autorun::kept_browser::{Ended, KeptBrowser};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use v2_lib::api_templates::fixture::{Creates, Fixture, FixtureRun, FixtureStep};
use v2_lib::api_templates::fixture_run::Clock;
use v2_lib::api_templates::here::{confirm_fixture, Here};
use v2_lib::api_templates::runner::RUN_LIMIT;
use v2_lib::api_templates::{fixture_store, store as template_store, ApiTemplate, Proven};
use v2_lib::autorun::accounts::{save_accounts, Account};
use v2_lib::autorun::edits::{check_edits, SETUP_KEPT};
use v2_lib::autorun::lease::{self, Held};
use v2_lib::autorun::nav::{check_project_rules, save_nav, ModulePath, NavFile};
use v2_lib::autorun::needs_records::RecordValues;
use v2_lib::autorun::setup_find::FoundRecord;
use v2_lib::autorun::preconditions::{NoDb, PreconditionDb};
use v2_lib::autorun::replay::{run_cases, Browsers, CaseToRun};
use v2_lib::autorun::replay_to::{replay_to_checked, ReplayEnd, ReplayRequest, ReplayState};
use v2_lib::autorun::setup::{
    self, check_saved, not_built, prepare_case, prepare_case_kept, prepare_case_within, resolve, CaseData, FixtureValues, Prepared,
    NOT_WORKED_HERE,
};
use v2_lib::autorun::needs_build::{MakeWay, MayBuild, STOPPED};
use v2_lib::autorun::needs_records::RunMemory;
use v2_lib::api_templates::runner::{claim, API_TEMPLATE_BUSY};
use v2_lib::autorun::{store, test_made, CaseScript, LocalRun, NeededRecord, Setup};
use v2_lib::browser::actions::Action;
use v2_lib::browser::cdp::{CdpError, Driver, Event};

const CLOCK: Clock = Clock { year: 2026, month: 10, day: 6, hour: 14, minute: 30, second: 0 };
const ACCOUNT: &str = "setupper";
/// A stop nobody asks for.
static NO_STOP: AtomicBool = AtomicBool::new(false);

/// A start with no watched browser to make way.
fn nothing_to_make_way(_: String) -> std::future::Ready<()> {
    std::future::ready(())
}

fn proven(mut t: ApiTemplate) -> ApiTemplate {
    t.proven = Some(Proven {
        at: "2026-10-01 09:00:00".into(),
        origin: "https://hr.example.internal".into(),
        account: "admin".into(),
        outputs: BTreeMap::new(),
        environment: None,
        via: None,
    });
    t
}

/// Makes a cycle in one request; hands back its id and name.
fn make_cycle() -> ApiTemplate {
    proven(
        serde_json::from_value(json!({
            "id": "make-cycle", "title": "Make a cycle", "module": "PMS", "effect": "create",
            "description": "d", "sources": ["x:1"], "antiforgery": { "page": PAGE },
            "params": [ { "name": "cycleName", "type": "string", "required": true } ],
            "steps": [ { "name": "Cycle setup", "method": "POST", "path": "/hr/pmsv10/performancecycle",
                         "query": { "handler": "SaveProgress" }, "form": { "CycleName": "{{cycleName}}" },
                         "capture": { "cycleId": "$.cycleId", "cycleName": "$.cycleName" } } ],
            "outputs": ["cycleId", "cycleName"]
        }))
        .unwrap(),
    )
}

fn fixture(id: &str) -> Fixture {
    Fixture {
        id: id.into(),
        name: format!("Fixture {id}"),
        account: ACCOUNT.into(),
        steps: vec![FixtureStep {
            template: "make-cycle".into(),
            params: [("cycleName".to_string(), "{{prefix}} cycle".to_string())].into(),
        }],
        outputs: [("cycle_id".to_string(), "{{steps.1.cycleId}}".to_string())].into(),
        creates: vec![Creates { kind: "cycle".into(), id: "{{steps.1.cycleId}}".into(), name: "{{steps.1.cycleName}}".into() }],
        skip_stages: vec![],
    }
}

fn the_cycle() -> Value {
    answer(200, json!({ "cycleId": 274, "cycleName": "AUTOTEST cycle" }))
}

/// A rig whose root holds the template, the setup fixture `own`, a shared
/// fixture `shared` (never run) and the `setupper` account.
fn setup_rig(responses: Vec<Value>) -> Rig {
    let r = rig(responses, None);
    let root = r.root.path();
    save_accounts(root, &[account(), Account { key: ACCOUNT.into(), ..account() }]).unwrap();
    template_store::save(root, ORG, PROJECT, &make_cycle()).unwrap();
    fixture_store::save(root, ORG, PROJECT, &fixture("own")).unwrap();
    fixture_store::save(root, ORG, PROJECT, &fixture("shared")).unwrap();
    r
}

/// The shared fixture built once, with `cycle_id` 100.
fn build_shared(root: &std::path::Path) {
    let run = FixtureRun {
        at: "2026-10-05 10:00:00".into(),
        ok: true,
        failed_step: None,
        detail: None,
        outputs: [("cycle_id".to_string(), json!(100))].into(),
    };
    fixture_store::append_run(root, ORG, PROJECT, "shared", run).unwrap();
}

fn script(case_id: i32, setup: Option<&str>, steps: Value) -> CaseScript {
    let mut v = json!({ "case_id": case_id, "title": format!("case {case_id}"), "steps": steps });
    if let Some(f) = setup {
        v["setup"] = json!({ "fixture": f });
    }
    serde_json::from_value(v).unwrap()
}

/// Records that the live app showed `css` in the Leave area: the run checks
/// a locator a setup value was filled into against what was seen. A step
/// clicking `#c{{setup.cycle_id}}` needs some `#c<digits>` seen there (not
/// the draft's own id, which is new every run): with nothing seen, the
/// filled locator fits no sighting and the case is Blocked.
fn seen_on_leave(root: &std::path::Path, css: &str) {
    use v2_lib::browser::locator::{LocatorStep, Target};
    let t = Target::One(LocatorStep { css: Some(css.to_string()), ..LocatorStep::default() });
    v2_lib::autorun::discovery_map::record_matched(root, ORG, PROJECT, Some("Leave"), "/hr/leave", &t, 1).unwrap();
}

fn check(value: &str) -> Value {
    json!({ "kind": "check_text", "value": value })
}

/// What an older version of the app kept when a person approved case
/// `case_id`'s setup, for a fingerprint that matches nothing now. The app
/// no longer reads these files and never removes one: it is the person's
/// data. Gives back its path and text.
fn old_approval_file(root: &std::path::Path, case_id: i32) -> (std::path::PathBuf, String) {
    let dir = root.join("approvals");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{case_id}.json"));
    let text = json!({ "fingerprint": "0".repeat(64), "at": "2026-10-01 09:00:00" }).to_string();
    std::fs::write(&path, &text).unwrap();
    (path, text)
}

// ---- save-time refusals ---------------------------------------------------

#[test]
fn a_setup_naming_no_fixture_is_refused_at_save() {
    let sc = script(1, Some("nowhere"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    assert_eq!(check_saved(&sc, &[fixture("own")]), Err(vec!["setup: there is no fixture nowhere".to_string()]));
}

#[test]
fn an_unknown_fixture_or_output_is_refused_at_save() {
    let sc = script(
        1,
        None,
        json!([{ "step_number": 1, "actions": [
            check("{{fixture.own.cycle_id}}"),
            check("{{fixture.own.nothing}}"),
            check("{{fixture.ghost.cycle_id}}")
        ] }]),
    );
    assert_eq!(
        check_saved(&sc, &[fixture("own")]),
        Err(vec![
            "{{fixture.own.nothing}}: there is no such fixture output".to_string(),
            "{{fixture.ghost.cycle_id}}: there is no such fixture output".to_string(),
        ])
    );
}

#[test]
fn an_unknown_setup_output_is_refused_at_save() {
    let sc = script(
        1,
        Some("own"),
        json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}"), check("{{setup.suite_id}}")] }]),
    );
    assert_eq!(
        check_saved(&sc, &[fixture("own")]),
        Err(vec!["{{setup.suite_id}}: fixture Fixture own has no output suite_id".to_string()])
    );
}

/// Every save path goes through `nav::check_project_rules`.
#[test]
fn the_project_rules_refuse_an_unknown_fixture_output() {
    let r = setup_rig(vec![]);
    let bad = script(5, None, json!([{ "step_number": 1, "actions": [check("{{fixture.own.nothing}}")] }]));
    assert_eq!(
        check_project_rules(r.root.path(), ORG, PROJECT, &[bad]),
        Err("case 5: {{fixture.own.nothing}}: there is no such fixture output".to_string())
    );
    let good = script(5, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    assert_eq!(check_project_rules(r.root.path(), ORG, PROJECT, &[good]), Ok(()));
}

// ---- resolving --------------------------------------------------------------

#[test]
fn fixture_and_setup_values_are_put_into_a_copy() {
    let sc = script(
        1,
        Some("own"),
        json!([{ "step_number": 1, "actions": [
            { "kind": "navigate", "url": "https://hr.example.internal/hr/cycle/{{fixture.shared.cycle_id}}" },
            { "kind": "fill", "selector": { "css": "#name" }, "value": "draft {{setup.cycle_id}}" },
            check("{{fixture.shared.cycle_id}} and {{setup.cycle_id}}")
        ] }]),
    );
    let fixtures = BTreeMap::from([(
        "shared".to_string(),
        FixtureValues { name: "Shared".into(), outputs: Some([("cycle_id".to_string(), json!(100))].into()) },
    )]);
    let out = resolve(&sc, &fixtures, &[("cycle_id".to_string(), json!(274))].into(), &Default::default()).unwrap();
    let text = serde_json::to_string(&out.steps).unwrap();
    assert!(text.contains("/hr/cycle/100"), "{text}");
    assert!(text.contains("draft 274"), "{text}");
    assert!(text.contains("100 and 274"), "{text}");
    assert!(!text.contains("{{"), "{text}");
    // Everything else is as it was; the original is untouched.
    assert_eq!(CaseScript { steps: sc.steps.clone(), ..out.clone() }, sc);
}

#[test]
fn a_fixture_never_built_blocks_with_the_sentence() {
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}")] }]));
    let fixtures = BTreeMap::from([("shared".to_string(), FixtureValues { name: "Shared draft".into(), outputs: None })]);
    assert_eq!(
        resolve(&sc, &fixtures, &BTreeMap::new(), &Default::default()),
        Err("fixture Shared draft has not been built - run it from API Templates, Fixtures".to_string())
    );
    assert_eq!(not_built("Shared draft"), "fixture Shared draft has not been built - run it from API Templates, Fixtures");
}

#[tokio::test]
async fn an_unbuilt_shared_fixture_blocks_the_case_before_anything_opens() {
    let _slot = crate::serial::api_template_run();
    let mut r = setup_rig(vec![]);
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}")] }]));
    let got = prepare_case(&mut r.browsers, r.root.path(), ORG, PROJECT, &sc, &CaseData::none(), &quick(), &NO_STOP).await;
    assert_eq!(got.map(|p| p.script).map_err(|not| not.why), Err(not_built("Fixture shared")));
    assert_eq!(r.browsers.opened, 0);

    build_shared(r.root.path());
    let got = prepare_case(&mut r.browsers, r.root.path(), ORG, PROJECT, &sc, &CaseData::none(), &quick(), &NO_STOP).await.unwrap();
    assert!(serde_json::to_string(&got.script.steps).unwrap().contains("\"100\""));
    assert_eq!(r.browsers.opened, 0, "a shared draft opens nothing");
}

// ---- the unattended run ----------------------------------------------------

/// The setup's browser (the template runner's page) or the case's own.
enum Either {
    Setup(App),
    Case(ScriptedDriver),
}

impl Driver for Either {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, CdpError> {
        match self {
            Either::Setup(d) => d.call(method, params).await,
            Either::Case(d) => d.call(method, params).await,
        }
    }
    async fn wait_event(&mut self, method: &str, limit: std::time::Duration) -> Result<Event, CdpError> {
        match self {
            Either::Setup(d) => d.wait_event(method, limit).await,
            Either::Case(d) => d.wait_event(method, limit).await,
        }
    }
    fn forget_events(&mut self) {
        match self {
            Either::Setup(d) => d.forget_events(),
            Either::Case(d) => d.forget_events(),
        }
    }
    fn take_dialogs(&mut self) -> Vec<String> {
        match self {
            Either::Setup(d) => d.take_dialogs(),
            Either::Case(d) => d.take_dialogs(),
        }
    }
    fn set_deadline(&mut self, deadline: Option<Instant>) {
        match self {
            Either::Setup(d) => d.set_deadline(deadline),
            Either::Case(d) => d.set_deadline(deadline),
        }
    }
    // The case's page is a `ScriptedDriver`, whose guard is real to it.
    async fn guard_saves(&mut self, patterns: &[String]) -> Result<(), CdpError> {
        match self {
            Either::Setup(d) => d.guard_saves(patterns).await,
            Either::Case(d) => d.guard_saves(patterns).await,
        }
    }
    fn is_guarding_saves(&self) -> bool {
        match self {
            Either::Setup(d) => d.is_guarding_saves(),
            Either::Case(d) => d.is_guarding_saves(),
        }
    }
    fn take_save_blocked(&mut self) -> Option<String> {
        match self {
            Either::Setup(d) => d.take_save_blocked(),
            Either::Case(d) => d.take_save_blocked(),
        }
    }
}

/// A setup's browser, then the case's, and again for a retry; records
/// what happened, in order, and whether the setup's account was still
/// leased when the case's browser opened.
struct Ordered {
    setups: std::collections::VecDeque<App>,
    cases: std::collections::VecDeque<ScriptedDriver>,
    /// The next browser asked for is a setup's.
    want_setup: bool,
    events: Arc<Mutex<Vec<String>>>,
    env: String,
    checks: Arc<Mutex<Vec<String>>>,
}

impl Browsers for Ordered {
    type D = Either;
    async fn open(&mut self) -> Result<Either, String> {
        if self.want_setup {
            if let Some(app) = self.setups.pop_front() {
                self.want_setup = false;
                self.events.lock().unwrap().push("setup opened".into());
                return Ok(Either::Setup(app));
            }
        }
        let held = lease::is_held(&self.env, ACCOUNT);
        self.events.lock().unwrap().push(format!("case opened, setup account leased: {held}"));
        self.want_setup = true;
        self.cases.pop_front().map(Either::Case).ok_or_else(|| "no browser left".to_string())
    }
    async fn close(&mut self, d: Either) {
        let what = match &d {
            Either::Setup(_) => "setup closed",
            Either::Case(_) => "case closed",
        };
        if let Either::Case(c) = &d {
            let mut checks = self.checks.lock().unwrap();
            for p in c.calls_to("Runtime.callFunctionOn") {
                if let Some(v) = p["arguments"][0]["value"].as_str() {
                    checks.push(v.to_string());
                }
            }
        }
        self.events.lock().unwrap().push(what.into());
    }
}

/// A case page whose `check_text` passes only for the values given.
fn case_page(pass: &'static [&'static str]) -> ScriptedDriver {
    ScriptedDriver::new(move |method, params| match method {
        "Runtime.evaluate" if params["expression"] == "document" => Ok(json!({ "result": { "objectId": "doc" } })),
        "Runtime.callFunctionOn" => {
            let arg = params["arguments"][0]["value"].as_str().unwrap_or("");
            Ok(json!({ "result": { "value": pass.contains(&arg) } }))
        }
        "Page.captureScreenshot" => Ok(json!({ "data": "/9j/4AAQ" })),
        _ => Ok(json!({})),
    })
}

fn new_run() -> LocalRun {
    LocalRun { video_unavailable: false, changed_cases: vec![], suite: None,
        id: "run-setup".into(),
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

fn ordered(r: &mut Rig, case: ScriptedDriver) -> Ordered {
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    Ordered {
        setups: r.browsers.next.take().into_iter().collect(),
        cases: [case].into(),
        want_setup: true,
        events: Arc::default(),
        env,
        checks: Arc::default(),
    }
}

async fn run_one(r: &Rig, browsers: &mut Ordered, case_id: i32) -> LocalRun {
    run_with(r, browsers, case_id, false).await
}

async fn run_with(r: &Rig, browsers: &mut Ordered, case_id: i32, retry: bool) -> LocalRun {
    let mut run = new_run();
    let cancel = AtomicBool::new(false);
    let cases = [CaseToRun { case_id, title: format!("case {case_id}"), module: None }];
    run_cases(browsers, r.root.path(), ORG, PROJECT, &mut run, &cases, None, retry, &quick(), &cancel, &mut |_| {})
        .await
        .unwrap();
    run
}

/// The setup runs after the preconditions and before the case's browser
/// opens; its browser is closed and its lease let go first; its outputs and
/// a shared fixture's reach the steps through a copy; what it made carries
/// the case's id; the saved script is unchanged.
#[tokio::test]
async fn a_setup_runs_before_the_case_signs_in_and_its_outputs_reach_the_steps() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    build_shared(r.root.path());
    let sc = script(
        1,
        Some("own"),
        json!([{ "step_number": 1, "actions": [check("cycle {{setup.cycle_id}}"), check("{{fixture.shared.cycle_id}}")] }]),
    );
    store::save_script(r.root.path(), &sc).unwrap();
    let saved_before = std::fs::read_to_string(r.root.path().join("scripts").join("case-1.json")).unwrap();

    let mut browsers = ordered(&mut r, case_page(&["cycle 274", "100"]));
    let run = run_one(&r, &mut browsers, 1).await;

    let case = &run.cases[0];
    assert_eq!(case.proposed, "Passed", "{case:?}");
    assert_eq!(
        *browsers.events.lock().unwrap(),
        vec!["setup opened", "setup closed", "case opened, setup account leased: false", "case closed"]
    );
    assert_eq!(*browsers.checks.lock().unwrap(), vec!["cycle 274", "100"]);
    assert_eq!(r.sign_ins(), 1, "the setup signed in once, as its fixture's account");

    let made = test_made::list(r.root.path());
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!((made[0].id.as_str(), made[0].case_id), ("274", Some(1)));
    assert_eq!(made[0].fixture, "own");

    assert_eq!(std::fs::read_to_string(r.root.path().join("scripts").join("case-1.json")).unwrap(), saved_before);
    assert_eq!(store::load_script(r.root.path(), 1).unwrap().unwrap(), sc);
}

/// Review Focus 2: no approval is asked for. A setup never approved, with
/// an old approval file on disk for a fingerprint that matches nothing,
/// runs on an unattended run and its case passes; the old file is left
/// exactly as it was.
#[tokio::test]
async fn a_setup_runs_unattended_without_any_approval() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    let sc = script(2, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(r.root.path(), &sc).unwrap();
    let (old, text) = old_approval_file(r.root.path(), 2);

    let mut browsers = ordered(&mut r, case_page(&["274"]));
    let run = run_one(&r, &mut browsers, 2).await;
    let case = &run.cases[0];
    assert_eq!(case.proposed, "Passed", "{case:?}");
    assert!(!case.reason.contains("approv"), "{}", case.reason);
    assert_eq!(
        *browsers.events.lock().unwrap(),
        vec!["setup opened", "setup closed", "case opened, setup account leased: false", "case closed"]
    );
    assert_eq!(r.sign_ins(), 1);
    assert_eq!(test_made::list(r.root.path())[0].case_id, Some(2));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), text, "an old approval file is left alone");
}

/// A transient failure runs the case again from a fresh draft: the setup
/// runs again first, and the second go uses what that run gave.
#[tokio::test]
async fn a_retry_makes_a_fresh_draft_and_uses_it() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle(), answer(200, json!({ "cycleId": 275, "cycleName": "AUTOTEST cycle" }))]);
    let sc = script(14, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(r.root.path(), &sc).unwrap();

    // The first go's browser stops answering: a transient failure.
    let silent = ScriptedDriver::new(|method, _| match method {
        "Runtime.evaluate" => Err(CdpError::Closed),
        _ => Ok(json!({})),
    });
    let second_page = r.another_page();
    let mut browsers = ordered(&mut r, silent);
    browsers.setups.push_back(second_page);
    browsers.cases.push_back(case_page(&["275"]));
    let run = run_with(&r, &mut browsers, 14, true).await;

    let case = &run.cases[0];
    assert!(case.retried.is_some(), "{case:?}");
    assert_eq!(case.proposed, "Passed", "{case:?}");
    assert_eq!(
        *browsers.events.lock().unwrap(),
        vec![
            "setup opened",
            "setup closed",
            "case opened, setup account leased: false",
            "case closed",
            "setup opened",
            "setup closed",
            "case opened, setup account leased: false",
            "case closed",
        ]
    );
    assert_eq!(*browsers.checks.lock().unwrap(), vec!["275"], "the second go checks the second draft");
    let made: Vec<(String, Option<i32>)> =
        test_made::list(r.root.path()).into_iter().map(|m| (m.id, m.case_id)).collect();
    assert_eq!(made, vec![("274".to_string(), Some(14)), ("275".to_string(), Some(14))]);
}

/// A transient failure whose retry cannot make a fresh draft: the second
/// go never starts, the first go's record stays, and the reason says the
/// setup failed - never that a browser did not open.
#[tokio::test]
async fn a_retry_whose_setup_fails_says_the_setup_failed() {
    use v2_lib::autorun::transient::RETRY_NOT_STARTED;
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle(), answer(500, json!({ "error": "no" }))]);
    let sc = script(15, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(r.root.path(), &sc).unwrap();

    let silent = ScriptedDriver::new(|method, _| match method {
        "Runtime.evaluate" => Err(CdpError::Closed),
        _ => Ok(json!({})),
    });
    let second_page = r.another_page();
    let mut browsers = ordered(&mut r, silent);
    browsers.setups.push_back(second_page);
    let run = run_with(&r, &mut browsers, 15, true).await;

    let case = &run.cases[0];
    let first = case.retried.clone().expect("the first try's sentence is kept");
    // The first go's setup worked, so the fixture is confirmed here and the
    // second go's failure keeps today's sentence.
    let not_started = format!("{first}{RETRY_NOT_STARTED}setup failed: step 1: ");
    assert!(case.reason.starts_with(&not_started), "{}", case.reason);
    assert!(case.reason.ends_with(')'), "{}", case.reason);
    assert!(!case.reason.contains("the browser did not open"), "{}", case.reason);
    assert_eq!(case.proposed, "Blocked");
}

/// A failed setup run Blocks the case with the fixture's own sentence, and
/// leaves nothing open.
#[tokio::test]
async fn a_failed_setup_blocks_with_the_fixtures_sentence() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![answer(500, json!({ "error": "no" }))]);
    let sc = script(3, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    let got = prepare_case_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        &sc,
        &CaseData::none(),
        &quick(),
        &NO_STOP,
        &mut nothing_to_make_way,
        RUN_LIMIT,
        &QUICK_PAUSES,
        CLOCK,
    )
    .await;
    let why = got.unwrap_err().why;
    assert!(why.starts_with("setup failed: ") && why.contains("(step 1: "), "{why}");
    assert_eq!((r.browsers.opened, r.browsers.closed), (1, 1));
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    assert!(!lease::is_held(&env, ACCOUNT));
}

/// A setup value filled into a step's own locator must have the shape of
/// what was seen there: digits where digits were seen. Otherwise the case
/// is Blocked, naming the step.
#[tokio::test]
async fn a_setup_value_filled_into_a_locator_must_fit_what_was_seen() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    for (given, blocked) in [(json!(10071), false), (json!("draft-7"), true)] {
        let mut r = setup_rig(vec![answer(200, json!({ "cycleId": given, "cycleName": "AUTOTEST cycle" }))]);
        let root = r.root.path().to_path_buf();
        let mut sc = script(
            30,
            Some("own"),
            json!([{ "step_number": 1, "actions": [
                { "kind": "click", "selector": { "css": "div[data-cycle-id=\"{{setup.cycle_id}}\"]" } }
            ] }]),
        );
        sc.area = Some("Leave".into());
        store::save_script(&root, &sc).unwrap();
        seen_on_leave(&root, "div[data-cycle-id=\"10066\"]");
        let got = prepare_case_within(
            &mut r.browsers,
            &root,
            ORG,
            PROJECT,
            &sc,
            &CaseData::none(),
            &quick(),
            &NO_STOP,
            &mut nothing_to_make_way,
            RUN_LIMIT,
            &QUICK_PAUSES,
            CLOCK,
        )
        .await
        .map(|p| p.script.steps);
        if blocked {
            assert_eq!(
                got.map_err(|not| not.why),
                Err("Step 1: div[data-cycle-id=\"draft-7\"], as filled in, does not fit what was seen on the live app. Explore that screen again with discovery, or check the value the setup or fixture gives.".to_string())
            );
        } else {
            let steps = got.expect("a digits id fits");
            assert_eq!(serde_json::to_value(&steps).unwrap()[0]["actions"][0]["selector"]["css"], json!("div[data-cycle-id=\"10071\"]"));
        }
    }
}

/// A setup value the script types, then looks for inside a longer text,
/// is the script's own data at save and at run time alike: the case runs
/// unblocked, unattended and one supervised step at a time.
#[tokio::test]
async fn a_setup_value_typed_then_looked_for_runs_unblocked() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    let root = r.root.path().to_path_buf();
    let mut f = fixture("own");
    f.outputs.insert("cycle_name".into(), "{{steps.1.cycleName}}".into());
    fixture_store::save(&root, ORG, PROJECT, &f).unwrap();
    let mut sc = script(
        41,
        Some("own"),
        json!([
            { "step_number": 1, "actions": [{ "kind": "fill", "selector": { "css": "#name" }, "value": "{{setup.cycle_name}}" }] },
            { "step_number": 2, "actions": [
                { "kind": "expect_visible", "selector": { "text": "Draft {{setup.cycle_name}} Pending" } }
            ] }
        ]),
    );
    sc.area = Some("Leave".into());
    store::save_script(&root, &sc).unwrap();
    seen_on_leave(&root, "#name");
    // It saves: the text holds the value step 1 typed.
    let map = v2_lib::autorun::discovery_map::load_map(&root, ORG, PROJECT).unwrap();
    let components = v2_lib::autorun::components::load_components(&root, ORG, PROJECT).unwrap();
    assert_eq!(v2_lib::autorun::seen_check::check_seen(&map, &components, &sc, &[], None), Ok(()));

    let prepared = prepare_case_within(
        &mut r.browsers,
        &root,
        ORG,
        PROJECT,
        &sc,
        &CaseData::none(),
        &quick(),
        &NO_STOP,
        &mut nothing_to_make_way,
        RUN_LIMIT,
        &QUICK_PAUSES,
        CLOCK,
    )
    .await
    .expect("the typed value is the script's own data when filled in too");
    let steps = serde_json::to_value(&prepared.script.steps).unwrap();
    assert_eq!(steps[1]["actions"][0]["selector"]["text"], json!("Draft AUTOTEST cycle Pending"));

    // One supervised step at a time: step 2 alone, with step 1 filled in
    // from what the start gave.
    setup::remember(41, prepared.setup_outputs.clone(), RecordValues::default());
    let step = setup::resolve_step(&root, ORG, PROJECT, 41, &sc.steps[1]).expect("step 2 runs on its own too");
    assert_eq!(serde_json::to_value(&step).unwrap()["actions"][0]["selector"]["text"], json!("Draft AUTOTEST cycle Pending"));
    setup::forget(41);
}

// ---- no approval ------------------------------------------------------------

/// A change to the setup's fixture or to a template it runs never stops the
/// setup: the next start runs what is saved now.
#[tokio::test]
async fn a_setup_runs_what_is_saved_now_after_any_change() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    let root = r.root.path().to_path_buf();
    let sc = script(4, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(&root, &sc).unwrap();
    let mut f = fixture("own");
    f.steps[0].params.insert("cycleName".into(), "{{prefix}} another cycle".into());
    fixture_store::save(&root, ORG, PROJECT, &f).unwrap();
    let mut t = make_cycle();
    t.description = "makes a cycle, described again".into();
    template_store::save(&root, ORG, PROJECT, &t).unwrap();

    let got = prepare_case(&mut r.browsers, &root, ORG, PROJECT, &sc, &CaseData::none(), &quick(), &NO_STOP).await.unwrap();
    assert_eq!(serde_json::to_value(&got.script.steps).unwrap()[0]["actions"][0]["value"], json!("274"));
    assert_eq!((r.browsers.opened, r.browsers.closed), (1, 1));
}

#[test]
fn the_editor_view_says_what_the_setup_does() {
    let r = setup_rig(vec![]);
    let root = r.root.path();
    let sc = script(8, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    let v = setup::view(root, ORG, PROJECT, &sc).unwrap().unwrap();
    assert_eq!(v.fixture_name, "Fixture own");
    assert_eq!(v.account, ACCOUNT);
    assert_eq!(v.steps, vec!["Make a cycle: cycleName = {{prefix}} cycle"]);
    assert_eq!(v.creates, vec!["cycle {{steps.1.cycleName}}"]);
    let shown = serde_json::to_value(&v).unwrap();
    let mut keys: Vec<&str> = shown.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, vec!["account", "creates", "fixture_name", "steps"], "no approval state in what the editor is shown");
    assert_eq!(setup::view(root, ORG, PROJECT, &script(8, None, json!([]))).unwrap(), None);
}

// ---- the replay to a step ------------------------------------------------------

fn leave_area() -> ModulePath {
    serde_json::from_value(json!({
        "module": "Leave",
        "area": "Leave",
        "clicks": [ { "role": "link", "name": "Leave", "exact": true } ],
        "arrived": "/hr/leave",
        "recorded": "2026-10-05T10:00:00Z"
    }))
    .unwrap()
}

/// Part 4's replay to step N runs the setup too, with no approval, before
/// anything signs in, and keeps what it gave for the steps the person runs
/// next.
#[tokio::test]
async fn a_replay_to_a_step_runs_the_setup_first() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    let root = r.root.path().to_path_buf();
    save_nav(&root, ORG, PROJECT, &NavFile { direct_urls: false, modules: vec![leave_area()], save_words: vec![], protected: vec![] })
        .unwrap();
    let mut sc = script(
        9,
        Some("own"),
        json!([
            { "step_number": 1, "actions": [{ "kind": "click", "selector": { "css": "#c{{setup.cycle_id}}" } }] },
            { "step_number": 2, "actions": [check("{{setup.cycle_id}}")] }
        ]),
    );
    sc.area = Some("Leave".into());
    store::save_script(&root, &sc).unwrap();
    seen_on_leave(&root, "#c100");

    let (mut d, app) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let req = ReplayRequest { case_id: 9, step: 2, db_read_access: false };
    let (mut account, mut guarded, state) = (None, None, ReplayState::new());
    let mut held = Held::supervised();

    // What an earlier start gave, which the replay replaces.
    setup::remember(9, [("cycle_id".to_string(), json!(1))].into(), RecordValues::default());
    // Never approved, with an old approval file that matches nothing.
    let (old, text) = old_approval_file(&root, 9);
    let step2 = store::load_script(&root, 9).unwrap().unwrap().steps[1].clone();

    let end = replay_to_checked(
        &mut d,
        &mut r.browsers,
        &root,
        ORG,
        PROJECT,
        &req,
        &mut account,
        &mut held,
        &mut guarded,
        true,
        &quick(),
        &state,
        || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff },
        |_, _| {},
    )
    .await;
    assert!(matches!(end, ReplayEnd::Ready { case_id: 9, step: 2, .. }), "{end:?}");
    assert_eq!((r.browsers.opened, r.browsers.closed), (1, 1));
    assert!(app.log.lock().unwrap().contains(&"click #c274".to_string()), "{:?}", app.log.lock().unwrap());
    assert_eq!(test_made::list(&root)[0].case_id, Some(9));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), text, "an old approval file is left alone");

    // Step 2, run by the person next, gets what the setup gave.
    let filled = setup::resolve_step(&root, ORG, PROJECT, 9, &step2).unwrap();
    assert_eq!(serde_json::to_value(&filled.actions).unwrap()[0]["value"], json!("274"));
    // A case whose setup never ran here has no value to give.
    assert_eq!(
        setup::resolve_step(&root, ORG, PROJECT, 9_999, &step2),
        Err(setup::start_again("cycle_id"))
    );
}

/// The supervised browser signed in as the account the setup runs as: its
/// session is ended and its lease let go, the setup signs in as that
/// account, and the case's own sign-in takes the lease again.
#[tokio::test]
async fn a_setup_as_the_supervised_browsers_account_runs_and_the_case_signs_in_after() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _leases = crate::serial::account_leases();
    let mut r = setup_rig(vec![the_cycle()]);
    let root = r.root.path().to_path_buf();
    save_nav(&root, ORG, PROJECT, &NavFile { direct_urls: false, modules: vec![leave_area()], save_words: vec![], protected: vec![] })
        .unwrap();
    let mut as_admin = fixture("own");
    as_admin.account = "admin".into();
    fixture_store::save(&root, ORG, PROJECT, &as_admin).unwrap();
    let mut sc = script(17, Some("own"), json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": { "css": "#c{{setup.cycle_id}}" } }] },
        { "step_number": 2, "actions": [check("{{setup.cycle_id}}")] }
    ]));
    sc.account = Some("admin".into());
    sc.area = Some("Leave".into());
    store::save_script(&root, &sc).unwrap();
    seen_on_leave(&root, "#c100");

    // The supervised browser holds admin.
    let mut held = Held::supervised();
    held.hold(&root, "admin").await.unwrap();
    let mut account = Some("admin".to_string());
    let env = v2_lib::environments::active_id(&root).unwrap();
    assert!(lease::is_held(&env, "admin"));

    let (mut d, app) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let req = ReplayRequest { case_id: 17, step: 2, db_read_access: false };
    let (mut guarded, state) = (None, ReplayState::new());
    let end = replay_to_checked(
        &mut d,
        &mut r.browsers,
        &root,
        ORG,
        PROJECT,
        &req,
        &mut account,
        &mut held,
        &mut guarded,
        true,
        &quick(),
        &state,
        || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff },
        |_, _| {},
    )
    .await;
    assert!(matches!(end, ReplayEnd::Ready { case_id: 17, step: 2, .. }), "{end:?}");
    assert_eq!((r.browsers.opened, r.browsers.closed), (1, 1), "the setup ran");
    assert_eq!(r.sign_ins(), 1, "the setup signed in as admin");
    assert_eq!(held.account(), Some("admin"), "the case's sign-in took the lease again");
    assert_eq!(account.as_deref(), Some("admin"));
    assert!(app.log.lock().unwrap().contains(&"click #c274".to_string()), "{:?}", app.log.lock().unwrap());
}

/// A supervised browser signed in as another account is left alone.
#[tokio::test]
async fn a_supervised_browser_on_another_account_is_left_alone() {
    let _leases = crate::serial::account_leases();
    let r = setup_rig(vec![]);
    let root = r.root.path();
    let mut held = Held::supervised();
    held.hold(root, "admin").await.unwrap();
    let mut account = Some("admin".to_string());
    let mut d = common::FakePage::default().driver();
    setup::make_way(&mut d, &mut account, &mut held, ACCOUNT, &quick()).await;
    assert_eq!(held.account(), Some("admin"));
    assert_eq!(account.as_deref(), Some("admin"));
    assert!(d.calls.is_empty(), "{:?}", d.methods());
}

// ---- old scripts and repairs ---------------------------------------------------

#[test]
fn an_old_script_round_trips_byte_identical() {
    let old = r#"{
  "case_id": 12,
  "title": "Old",
  "account": "admin",
  "steps": [
    {
      "step_number": 1,
      "actions": [
        {
          "kind": "check_text",
          "value": "ok"
        }
      ]
    }
  ],
  "preconditions": [
    {
      "flow": "cycle",
      "stage": "published",
      "value": 5
    }
  ]
}"#;
    let sc: CaseScript = serde_json::from_str(old).unwrap();
    assert_eq!(sc.setup, None);
    assert_eq!(serde_json::to_string_pretty(&sc).unwrap(), old);

    let with = CaseScript { setup: Some(Setup { fixture: "own".into() }), ..sc };
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains(r#""setup":{"fixture":"own"}"#), "{text}");
    assert_eq!(serde_json::from_str::<CaseScript>(&text).unwrap(), with);
}

/// A setup writes data, so a repair may not add, change or remove one.
#[test]
fn a_repair_cannot_touch_the_setup() {
    let steps = json!([{ "step_number": 1, "actions": [check("ok")] }]);
    let none = script(13, None, steps.clone());
    let own = script(13, Some("own"), steps.clone());
    let shared = script(13, Some("shared"), steps);
    for (old, new) in [(&none, &own), (&own, &shared), (&own, &none)] {
        assert_eq!(check_edits(old, new, None), Err(SETUP_KEPT.to_string()));
    }
    assert_eq!(check_edits(&own, &own, None), Ok(()));
}

/// The approval mechanism is gone from the crate: nothing approves a
/// setup, reads an approval, asks for one again or Blocks a case for want
/// of one. A lexical tripwire, not proof.
#[test]
fn nothing_in_the_crate_approves_or_reads_a_setup_approval() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert!(!src.join("autorun").join("approvals.rs").exists());
    let mut found = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                for needle in [
                    "approvals::",
                    "mod approvals",
                    "auto_run_approve_setup",
                    "auto_run_withdraw_setup",
                    "auto_run_unapproved_setups",
                    "needs_reapproval",
                    "NOT_APPROVED",
                    "setup not approved",
                ] {
                    if text.contains(needle) {
                        found.push(format!("{}: {needle}", p.strip_prefix(&src).unwrap().to_string_lossy()));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

/// A case whose setup runs as `admin`, the account the supervised browser
/// holds, in the Leave area; with `steps` as given.
fn admin_case(root: &std::path::Path, case_id: i32, steps: Value) -> CaseScript {
    save_nav(root, ORG, PROJECT, &NavFile { direct_urls: false, modules: vec![leave_area()], save_words: vec![], protected: vec![] })
        .unwrap();
    let mut as_admin = fixture("own");
    as_admin.account = "admin".into();
    fixture_store::save(root, ORG, PROJECT, &as_admin).unwrap();
    let mut sc = script(case_id, Some("own"), steps);
    sc.account = Some("admin".into());
    sc.area = Some("Leave".into());
    store::save_script(root, &sc).unwrap();
    sc
}

/// Replays `sc` to step 2 with the supervised browser signed in as admin;
/// gives the end, and the account and lease the browser has afterwards.
async fn replay_signed_in(r: &mut Rig, sc: &CaseScript) -> (ReplayEnd, Option<String>, Held, ScriptedDriver) {
    let root = r.root.path().to_path_buf();
    let mut held = Held::supervised();
    held.hold(&root, "admin").await.unwrap();
    let mut account = Some("admin".to_string());
    let (mut d, _app) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let req = ReplayRequest { case_id: sc.case_id, step: 2, db_read_access: false };
    let (mut guarded, state) = (None, ReplayState::new());
    let end = replay_to_checked(
        &mut d,
        &mut r.browsers,
        &root,
        ORG,
        PROJECT,
        &req,
        &mut account,
        &mut held,
        &mut guarded,
        true,
        &quick(),
        &state,
        || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff },
        |_, _| {},
    )
    .await;
    (end, account, held, d)
}

/// The person is signed out only when the setup will run: a shared
/// fixture never built Blocks the case with the browser still signed in.
#[tokio::test]
async fn an_unbuilt_shared_fixture_blocks_with_the_supervised_browser_still_signed_in() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _leases = crate::serial::account_leases();
    let mut r = setup_rig(vec![the_cycle()]);
    let sc = admin_case(
        r.root.path(),
        19,
        json!([
            { "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}")] },
            { "step_number": 2, "actions": [check("{{setup.cycle_id}}")] }
        ]),
    );
    let (end, account, held, d) = replay_signed_in(&mut r, &sc).await;
    assert_eq!(end, ReplayEnd::Blocked(not_built("Fixture shared")));
    assert_eq!((account.as_deref(), held.account()), (Some("admin"), Some("admin")));
    assert!(d.calls.is_empty(), "the browser's session was not ended: {:?}", d.methods());
    assert_eq!(r.browsers.opened, 0);
}

/// A supervised start whose setup's step hangs: case 22.
fn hanging_setup() -> Rig {
    let r = setup_rig(vec![]);
    r.script.lock().unwrap().hang_after = Some(0);
    let sc = script(22, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(r.root.path(), &sc).unwrap();
    r
}

/// The step limit these tests give the setup: a short hang, never the
/// real 3 minutes.
const SHORT_STEP: std::time::Duration = std::time::Duration::from_millis(800);

/// Close answers at once while a setup runs, and stops it: the case is
/// Blocked with the stop's sentence.
#[tokio::test]
async fn close_answers_at_once_and_stops_a_running_setup() {
    use v2_lib::commands::autorun::{auto_run_close_browser, supervised_setup};
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = hanging_setup();
    let root = r.root.path().to_path_buf();
    let timing = quick();
    let preparing = v2_lib::autorun::case_start::Preparing::begin().unwrap();
    let began = Instant::now();
    let (blocked, closed_in) = tokio::join!(
        supervised_setup(&mut r.browsers, || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff }, &root, ORG, PROJECT, 22, &timing, preparing.cancel(), SHORT_STEP, &QUICK_PAUSES),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let at = Instant::now();
            tokio::time::timeout(std::time::Duration::from_millis(300), auto_run_close_browser())
                .await
                .expect("Close answered while the setup ran")
                .unwrap();
            at.elapsed()
        }
    );
    assert!(closed_in < std::time::Duration::from_millis(300), "{closed_in:?}");
    assert!(blocked.stopped && blocked.blocked.is_none(), "{blocked:?}");
    assert!(began.elapsed() < std::time::Duration::from_secs(5), "{:?}", began.elapsed());
    assert_eq!((r.browsers.opened, r.browsers.closed), (1, 1), "the setup's browser is closed");
}

/// Whether the supervised browser is open - what an unattended Start asks
/// first - is answered while a setup runs.
#[tokio::test]
async fn the_supervised_browser_question_is_answered_during_a_setup() {
    use v2_lib::commands::autorun::{supervised_session_is_open, supervised_setup};
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = hanging_setup();
    let root = r.root.path().to_path_buf();
    let timing = quick();
    let preparing = v2_lib::autorun::case_start::Preparing::begin().unwrap();
    let (blocked, open) = tokio::join!(
        supervised_setup(&mut r.browsers, || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff }, &root, ORG, PROJECT, 22, &timing, preparing.cancel(), SHORT_STEP, &QUICK_PAUSES),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            tokio::time::timeout(std::time::Duration::from_millis(300), supervised_session_is_open())
                .await
                .expect("answered while the setup ran")
        }
    );
    assert!(!open);
    // Nobody stopped it: the hanging step ran into its limit.
    let why = blocked.blocked.unwrap();
    assert!(why.starts_with("setup failed: ") && why.contains("(step 1: "), "{why}");
}

/// Changing a fixture a setup runs answers with what was saved and nothing
/// about approvals.
#[test]
fn a_fixture_change_says_nothing_about_approvals() {
    use v2_lib::ai_bridge::{api_fixture_save, BridgeContext};
    let _root = crate::serial::autorun();
    let r = setup_rig(vec![]);
    let root = r.root.path();
    store::set_root(root.to_path_buf());
    let sc = script(21, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(root, &sc).unwrap();

    let ctx = BridgeContext { org: ORG.into(), project: PROJECT.into(), api_writes: true, ..BridgeContext::default() };
    let mut changed = fixture("own");
    changed.steps[0].params.insert("cycleName".into(), "{{prefix}} cycle {{now:yyyyMMdd}}".into());
    let (status, out) = api_fixture_save(&ctx, &json!({ "fixture": changed }).to_string());
    assert_eq!(status, 200, "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v, json!({ "saved": "own", "replaced": true }));
}

/// Through the assistant's save: a declared repair of a setup script's
/// steps lands and says nothing about an approval.
#[tokio::test]
async fn an_assistant_repair_of_a_setup_scripts_steps_lands() {
    use v2_lib::ai_bridge::{route, BridgeContext};
    use v2_lib::steps_xml::{build_steps_xml, Step};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let _root = crate::serial::autorun();
    let r = setup_rig(vec![]);
    let root = r.root.path();
    store::set_root(root.to_path_buf());
    let sc = script(51, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(root, &sc).unwrap();

    let server = MockServer::start().await;
    let xml = build_steps_xml(&[Step { action: "Step 1".into(), expected: String::new(), shared: None, attachments: vec![] }]);
    Mock::given(method("GET"))
        .and(path(format!("/{ORG}/_apis/wit/workitems")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "value": [{
            "id": 51, "fields": { "System.Title": "case 51", "Microsoft.VSTS.TCM.Steps": xml }
        }] })))
        .mount(&server)
        .await;
    let client = v2_lib::ado::AdoClient::with_base_urls("tok".into(), server.uri(), server.uri());
    let ctx = BridgeContext { org: ORG.into(), project: PROJECT.into(), ..BridgeContext::default() };

    let repaired = json!({
        "scripts": [{ "case_id": 51, "title": "case 51", "setup": { "fixture": "own" },
                      "steps": [{ "step_number": 1, "actions": [check("Cycle {{setup.cycle_id}}")] }] }],
        "edits": [{ "case_id": 51, "steps": [1], "why": "the page shows the word Cycle first" }],
    })
    .to_string();
    common::see_scripts(root, ORG, PROJECT, &repaired);
    let (status, out) = route(&ctx, Some(&client), "POST", "/autorun-script", &repaired, "1.0.0").await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out.lines().next().unwrap(), "saved 1 script(s): case 51 (repaired)");
    assert!(!out.contains("needs_reapproval") && !out.contains("re-approval"), "{out}");
    let saved = store::load_script(root, 51).unwrap().unwrap();
    assert_eq!(saved.setup, Some(Setup { fixture: "own".into() }));
}

/// Removing a template a setup runs is a plain removal: nothing is said
/// about approvals.
#[test]
fn removing_a_template_a_setup_runs_says_nothing_about_approvals() {
    use v2_lib::commands::api_templates::remove_template_at;
    let _root = crate::serial::autorun();
    let r = setup_rig(vec![]);
    let root = r.root.path();
    let sc = script(71, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(root, &sc).unwrap();
    assert_eq!(remove_template_at(root, ORG, PROJECT, "make-cycle"), Ok(()));
    assert_eq!(template_store::load(root, ORG, PROJECT, "make-cycle").unwrap(), None);
}

/// An import that replaces a template a setup runs with a different body
/// says what it replaced, and nothing about approvals.
#[test]
fn an_import_that_changes_a_template_says_nothing_about_approvals() {
    use v2_lib::commands::api_templates::{export_at, import_at};
    const SENDER: &str = "Sender";
    let _root = crate::serial::autorun();
    let r = setup_rig(vec![]);
    let root = r.root.path();
    let out = tempfile::tempdir().unwrap();
    let sc = script(73, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]));
    store::save_script(root, &sc).unwrap();

    let mut changed = make_cycle();
    changed.description = "makes a cycle, renamed handler".into();
    template_store::save(root, ORG, SENDER, &changed).unwrap();
    let different = out.path().join("different.json");
    export_at(true, root, ORG, SENDER, &different).unwrap();
    let result = import_at(true, root, ORG, PROJECT, &different).unwrap();
    assert_eq!(result.replaced, vec!["Make a cycle"]);
    let shown = serde_json::to_value(&result).unwrap();
    assert!(shown.get("reapproval").is_none(), "{shown}");
}

/// `prepare_case_within` for case `case_id`'s script with the quick pauses.
async fn prepare(r: &mut Rig, sc: &CaseScript) -> Result<v2_lib::autorun::setup::Prepared, String> {
    prepare_case_within(
        &mut r.browsers,
        r.root.path(),
        ORG,
        PROJECT,
        sc,
        &CaseData::none(),
        &quick(),
        &NO_STOP,
        &mut nothing_to_make_way,
        RUN_LIMIT,
        &QUICK_PAUSES,
        CLOCK,
    )
    .await.map_err(|not| not.why)
}

fn own_here(r: &Rig) -> Here {
    fixture_store::list(r.root.path(), ORG, PROJECT).unwrap().into_iter().find(|s| s.fixture.id == "own").unwrap().here
}

fn setup_script(case_id: i32) -> CaseScript {
    script(case_id, Some("own"), json!([{ "step_number": 1, "actions": [check("{{setup.cycle_id}}")] }]))
}

#[tokio::test]
async fn an_unconfirmed_setup_fixture_that_fails_blocks_with_not_worked_here_yet() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![answer(500, json!({ "error": "no" }))]);
    let err = prepare(&mut r, &setup_script(30)).await.unwrap_err();
    assert!(err.contains("this fixture has not worked on this environment yet"), "{err}");
    assert!(err.contains(NOT_WORKED_HERE) && err.starts_with("setup failed: "), "{err}");
    assert!(matches!(own_here(&r), Here::Failed { .. }), "the failure is recorded");
}

#[tokio::test]
async fn a_confirmed_setup_fixture_that_fails_blocks_with_todays_sentence() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![answer(500, json!({ "error": "no" }))]);
    confirm_fixture(r.root.path(), ORG, PROJECT, &fixture("own"), &[make_cycle()]).unwrap();
    assert_eq!(own_here(&r), Here::Confirmed { last_failure: None });
    let err = prepare(&mut r, &setup_script(31)).await.unwrap_err();
    assert!(err.starts_with("setup failed: ") && !err.contains(NOT_WORKED_HERE), "{err}");
    assert!(matches!(own_here(&r), Here::Confirmed { last_failure: Some(_) }), "a plain run only records the strike");
}

#[tokio::test]
async fn a_setup_with_no_account_here_counts_as_a_failure_of_the_fixture() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![]);
    let mut ghost = fixture("own");
    ghost.account = "ghost".into();
    fixture_store::save(r.root.path(), ORG, PROJECT, &ghost).unwrap();
    let err = prepare(&mut r, &setup_script(32)).await.unwrap_err();
    assert!(err.contains(NOT_WORKED_HERE), "{err}");
    assert_eq!(r.browsers.opened, 0, "nothing opened");
    assert!(matches!(own_here(&r), Here::Failed { .. }), "{:?}", own_here(&r));
}

#[tokio::test]
async fn an_unconfirmed_setup_fixture_that_works_becomes_confirmed() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![the_cycle()]);
    assert_eq!(own_here(&r), Here::Unconfirmed);
    prepare(&mut r, &setup_script(33)).await.expect("the setup ran");
    assert_eq!(own_here(&r), Here::Confirmed { last_failure: None });
}

#[tokio::test]
async fn a_plain_setup_run_never_rewrites_the_fixture() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = setup_rig(vec![answer(500, json!({ "error": "no" }))]);
    let file = fixture_store::fixtures_dir(r.root.path(), ORG, PROJECT).join("own.json");
    let before = std::fs::read(&file).unwrap();
    prepare(&mut r, &setup_script(34)).await.unwrap_err();
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

// ---- the record a saved setup finds ------------------------------------------

fn found(setup: &str, id: Option<&str>, name: &str) -> RecordValues {
    let mut records = RecordValues::default();
    records.insert(setup, FoundRecord { id: id.map(str::to_string), name: name.to_string() });
    records
}

fn needing(mut sc: CaseScript, setup: &str) -> CaseScript {
    sc.needs_records = vec![NeededRecord { setup: setup.to_string(), why: "the record".to_string() }];
    sc
}

#[test]
fn a_records_id_and_name_are_put_in_wherever_a_step_holds_a_value() {
    let sc = script(
        1,
        None,
        json!([{ "step_number": 1, "actions": [
            { "kind": "click", "selector": { "role": "row", "name": "{{record.Rating scale v1.2.name}}" } },
            { "kind": "click", "selector": { "css": "[data-id=\"{{record.rating  SCALE v1.2.id}}\"]" } },
            { "kind": "fill", "selector": { "css": "#a" }, "value": "{{ record.Rating scale v1.2.id }}" },
            { "kind": "expect_database", "sql": "SELECT 1 FROM dbo.Scale WHERE Id = {{record.Rating scale v1.2.id}}", "exists": true }
        ] }]),
    );
    // The name is matched as `find_setup` matches it: case and spacing.
    let records = found(" rating   Scale V1.2 ", Some("4"), "AUTOTEST Scale");
    let out = resolve(&sc, &BTreeMap::new(), &BTreeMap::new(), &records).unwrap();
    let actions = serde_json::to_value(&out.steps[0].actions).unwrap();
    assert_eq!(actions[0]["selector"]["name"], "AUTOTEST Scale");
    assert_eq!(actions[1]["selector"]["css"], "[data-id=\"4\"]");
    assert_eq!(actions[2]["value"], "4");
    assert_eq!(actions[3]["sql"], "SELECT 1 FROM dbo.Scale WHERE Id = N'4'");
}

#[test]
fn a_record_placeholder_with_no_value_blocks_the_case() {
    let said = |field: &str| Err(format!("the record of setup \"Rating scale\" gave no {field} - check its find rule"));
    let with_id = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    assert_eq!(resolve(&with_id, &BTreeMap::new(), &BTreeMap::new(), &RecordValues::default()), said("id"));
    // A find rule may answer with no id.
    let records = found("Rating scale", None, "AUTOTEST Scale");
    assert_eq!(resolve(&with_id, &BTreeMap::new(), &BTreeMap::new(), &records), said("id"));
    let with_name = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.name}}")] }]));
    let records = found("Rating scale", Some("4"), "  ");
    assert_eq!(resolve(&with_name, &BTreeMap::new(), &BTreeMap::new(), &records), said("name"));
}

#[tokio::test]
async fn a_case_with_no_record_value_is_blocked_before_its_setup_runs() {
    let _slot = crate::serial::api_template_run();
    let mut r = setup_rig(vec![]);
    let sc = script(1, Some("own"), json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    let got = prepare_case(&mut r.browsers, r.root.path(), ORG, PROJECT, &sc, &CaseData::none(), &quick(), &NO_STOP).await;
    assert_eq!(
        got.map(|p| p.script).map_err(|not| not.why),
        Err("the record of setup \"Rating scale\" gave no id - check its find rule".to_string())
    );
    assert_eq!(r.browsers.opened, 0);
}

#[test]
fn a_step_run_by_hand_is_blocked_too_never_typed_as_text() {
    let r = setup_rig(vec![]);
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    assert_eq!(
        setup::resolve_step(r.root.path(), ORG, PROJECT, 1, &sc.steps[0]),
        Err("the record of setup \"Rating scale\" gave no id - check its find rule".to_string())
    );
}

#[test]
fn a_record_is_refused_at_save_unless_needs_records_names_its_setup() {
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    assert_eq!(
        check_saved(&sc, &[]),
        Err(vec![
            "{{record.Rating scale.id}}: add Rating scale to needs_records, so the run looks for its record".to_string()
        ])
    );
    assert_eq!(check_saved(&needing(sc, "rating  SCALE"), &[]), Ok(()));
}

#[test]
fn a_record_gives_only_an_id_or_a_name() {
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.colour}}")] }]));
    assert_eq!(
        check_saved(&needing(sc, "Rating scale"), &[]),
        Err(vec!["{{record.Rating scale.colour}}: a record gives id or name".to_string()])
    );
}

/// A record needs no fixture: a project with none saves such a script.
#[test]
fn a_record_placeholder_saves_in_a_project_with_no_fixtures() {
    let dir = tempfile::tempdir().unwrap();
    let sc = script(5, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    assert_eq!(setup::check_saved_all(dir.path(), ORG, PROJECT, &[needing(sc, "Rating scale")]), Ok(()));
}

#[test]
fn a_record_placeholder_is_a_data_placeholder_to_the_seen_check() {
    assert!(v2_lib::autorun::seen_check::is_data_placeholder("record.Rating scale.id"));
    assert!(v2_lib::autorun::seen_check::is_data_placeholder(" record.X.id "));
    assert!(!v2_lib::autorun::seen_check::is_data_placeholder("records.X.id"));
}

#[test]
fn a_setups_name_never_hides_what_its_record_fills() {
    let sc = script(
        1,
        None,
        json!([{ "step_number": 1, "actions": [
            { "kind": "fill", "selector": { "css": "#a" }, "value": "{{record.Training session.name}}" },
            check("{{record.Password policy.id}}")
        ] }]),
    );
    let mut records = found("Training session", Some("4"), "AUTOTEST session");
    records.insert("Password policy", FoundRecord { id: Some("9".into()), name: "AUTOTEST policy".into() });
    let out = resolve(&sc, &BTreeMap::new(), &BTreeMap::new(), &records).unwrap();
    let actions = &out.steps[0].actions;
    assert!(matches!(&actions[0], Action::Fill { sensitive: false, .. }), "{:?}", actions[0]);
    assert!(matches!(&actions[1], Action::CheckText { sensitive: false, .. }), "{:?}", actions[1]);
}

// ---- a shared fixture built the first time a case needs it ------------------

/// The account of the shared fixture, where it has one of its own.
const SHARER: &str = "sharer";

/// One page per browser asked for; `log` keeps the order of what happened.
struct Pool {
    pages: std::collections::VecDeque<App>,
    opened: usize,
    log: Arc<Mutex<Vec<String>>>,
    /// Set as a browser opens: a person pressing Stop just then.
    stop_on_open: Option<Arc<AtomicBool>>,
}

impl Browsers for Pool {
    type D = App;
    async fn open(&mut self) -> Result<App, String> {
        let page = self.pages.pop_front().ok_or_else(|| "no browser left".to_string())?;
        self.opened += 1;
        self.log.lock().unwrap().push("open".into());
        if let Some(stop) = &self.stop_on_open {
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(page)
    }
    async fn close(&mut self, _d: App) {
        self.log.lock().unwrap().push("close".into());
    }
}

fn pool(r: &Rig, pages: usize) -> Pool {
    Pool { pages: (0..pages).map(|_| r.another_page()).collect(), opened: 0, log: Arc::default(), stop_on_open: None }
}

fn set_test_environment(root: &std::path::Path, on: bool) {
    v2_lib::environments::load_or_init(root, None).unwrap();
    let mut env = v2_lib::environments::active(root).unwrap();
    env.test_environment = on;
    let db = env.db_id.clone();
    v2_lib::environments::save_env(root, env, &[db]).unwrap();
}

/// `setup_rig` on a test environment.
fn build_rig(responses: Vec<Value>) -> Rig {
    let r = setup_rig(responses);
    set_test_environment(r.root.path(), true);
    r
}

fn shared_script(case_id: i32) -> CaseScript {
    script(case_id, None, json!([{ "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}")] }]))
}

/// A start of `sc` that may build, noting each account the watched browser
/// is asked to let go of.
async fn start_case(
    browsers: &mut Pool,
    r: &Rig,
    sc: &CaseScript,
    memory: &RunMemory,
    may: MayBuild,
    cancel: &AtomicBool,
) -> Result<Prepared, String> {
    let records = RecordValues::default();
    let data = CaseData { records: &records, memory, may };
    let log = browsers.log.clone();
    let mut way = move |key: String| {
        log.lock().unwrap().push(format!("way {key}"));
        std::future::ready(())
    };
    start_with(browsers, r, sc, &data, cancel, &mut way).await
}

async fn start_with(
    browsers: &mut Pool,
    r: &Rig,
    sc: &CaseScript,
    data: &CaseData<'_>,
    cancel: &AtomicBool,
    way: &mut impl MakeWay,
) -> Result<Prepared, String> {
    prepare_case_within(
        browsers,
        r.root.path(),
        ORG,
        PROJECT,
        sc,
        data,
        &quick(),
        cancel,
        way,
        RUN_LIMIT,
        &QUICK_PAUSES,
        CLOCK,
    )
    .await
    .map_err(|not| not.why)
}

fn first_value(p: &Prepared) -> Value {
    serde_json::to_value(&p.script.steps).unwrap()[0]["actions"][0]["value"].clone()
}

fn not_built_because(name: &str, why: &str) -> String {
    format!("{}, and building it failed: {why}", not_built(name))
}

#[tokio::test]
async fn a_shared_fixture_never_built_is_built_once_and_both_cases_get_it() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();

    let first = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap();
    assert_eq!((first_value(&first), first.built), (json!("274"), vec!["Fixture shared".to_string()]));
    let second = start_case(&mut b, &r, &shared_script(2), &memory, MayBuild::Yes, &NO_STOP).await.unwrap();
    assert_eq!((first_value(&second), second.built), (json!("274"), vec![]));
    assert_eq!(b.opened, 1, "a fixture that was built is never run again");
    let made = test_made::list(r.root.path());
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!((made[0].fixture.as_str(), made[0].case_id), ("shared", Some(1)));
}

#[tokio::test]
async fn a_failed_build_blocks_every_case_that_needs_it_and_is_not_tried_again() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![answer(500, json!({ "error": "no" })), the_cycle()]);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();

    let first = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(first.starts_with(&not_built_because("Fixture shared", "step 1: ")), "{first}");
    b.log.lock().unwrap().clear();
    let second = start_case(&mut b, &r, &shared_script(2), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert_eq!(second, first);
    assert_eq!(b.opened, 1);
    assert!(b.log.lock().unwrap().is_empty(), "nothing opens and nothing makes way for a case already Blocked");
}

#[tokio::test]
async fn a_build_nobody_may_make_says_todays_sentence_and_opens_nothing() {
    let _slot = crate::serial::api_template_run();
    let r = build_rig(vec![]);
    let mut b = pool(&r, 1);
    let memory = RunMemory::default();
    let todays = Err(not_built("Fixture shared"));

    let got = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::No("not here"), &NO_STOP).await;
    assert_eq!(got.map(|p| p.script), todays);
    set_test_environment(r.root.path(), false);
    let got = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(got.map(|p| p.script), todays);
    let mut no_save = shared_script(1);
    no_save.no_save = true;
    let got = start_case(&mut b, &r, &no_save, &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(got.map(|p| p.script), todays, "not a test environment");
    set_test_environment(r.root.path(), true);
    let got = start_with(&mut b, &r, &shared_script(1), &CaseData::none(), &NO_STOP, &mut nothing_to_make_way).await;
    assert_eq!(got.map(|p| p.script), todays, "a caller with no run data builds nothing");
    assert_eq!(b.opened, 0);
    assert!(b.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_build_refused_before_the_application_is_touched_is_not_remembered() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    let mut b = pool(&r, 0);
    let memory = RunMemory::default();
    let sc = shared_script(1);

    let held = claim().expect("the run slot is free");
    let got = start_case(&mut b, &r, &sc, &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(got.map(|p| p.script), Err(not_built_because("Fixture shared", API_TEMPLATE_BUSY)));
    drop(held);

    // No browser to be had.
    let why = start_case(&mut b, &r, &sc, &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(why.starts_with(&not_built_because("Fixture shared", "step 1: ")), "{why}");
    assert!(why.contains("the browser did not open"), "{why}");

    b.pages.push_back(r.another_page());
    let got = start_case(&mut b, &r, &sc, &memory, MayBuild::Yes, &NO_STOP).await.expect("it is tried again");
    assert_eq!(got.built, vec!["Fixture shared"]);
}

#[tokio::test]
async fn a_stop_during_a_build_is_not_a_failure() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    let sc = shared_script(1);
    let cancel = AtomicBool::new(false);
    let records = RecordValues::default();
    let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
    let mut stop = |_: String| {
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        std::future::ready(())
    };
    let got = start_with(&mut b, &r, &sc, &data, &cancel, &mut stop).await;
    assert_eq!(got.map(|p| p.script), Err(STOPPED.to_string()));

    b.pages = [r.another_page()].into();
    let got = start_case(&mut b, &r, &sc, &memory, MayBuild::Yes, &NO_STOP).await.expect("a stop is not remembered");
    assert_eq!(got.built, vec!["Fixture shared"]);
}

/// The shared fixture first, then the case's own setup, and the watched
/// browser makes way for each account in turn.
#[tokio::test]
async fn a_shared_fixture_is_built_before_the_cases_own_setup() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle(), answer(200, json!({ "cycleId": 275, "cycleName": "AUTOTEST cycle" }))]);
    let root = r.root.path();
    save_accounts(root, &[account(), Account { key: ACCOUNT.into(), ..account() }, Account { key: SHARER.into(), ..account() }])
        .unwrap();
    let mut shared = fixture("shared");
    shared.account = SHARER.into();
    fixture_store::save(root, ORG, PROJECT, &shared).unwrap();
    let sc = script(
        1,
        Some("own"),
        json!([{ "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}} then {{setup.cycle_id}}")] }]),
    );
    let mut b = pool(&r, 2);

    let got = start_case(&mut b, &r, &sc, &RunMemory::default(), MayBuild::Yes, &NO_STOP).await.unwrap();
    assert_eq!(first_value(&got), json!("274 then 275"));
    assert_eq!(got.built, vec!["Fixture shared"], "a setup's own draft is not a build");
    assert_eq!(*b.log.lock().unwrap(), vec!["way sharer", "open", "close", "way setupper", "open", "close"]);
}

/// Every refusal that needs no browser comes before the first build.
#[tokio::test]
async fn nothing_is_built_for_a_case_already_known_to_be_blocked() {
    use v2_lib::autorun::divergences::{report_in, update, DivergenceKind};
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![]);
    let root = r.root.path();
    let mut b = pool(&r, 1);
    let memory = RunMemory::default();
    let steps = |second: &str| {
        json!([{ "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}"), check(second)] }])
    };

    let unsaved = script(1, None, steps("{{fixture.zz.cycle_id}}"));
    let got = start_case(&mut b, &r, &unsaved, &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(got.map(|p| p.script), Err(not_built("zz")));

    let no_setup_fixture = script(1, Some("nowhere"), steps("x"));
    let why = start_case(&mut b, &r, &no_setup_fixture, &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(why.starts_with("setup failed: "), "{why}");

    let no_record = script(1, None, steps("{{record.Rating scale.id}}"));
    let got = start_case(&mut b, &r, &no_record, &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(
        got.map(|p| p.script),
        Err("the record of setup \"Rating scale\" gave no id - check its find rule".to_string())
    );

    // The case's own setup would be refused before its browser.
    let mut ghost = fixture("own");
    ghost.account = "ghost".into();
    fixture_store::save(root, ORG, PROJECT, &ghost).unwrap();
    let why = start_case(&mut b, &r, &script(1, Some("own"), steps("x")), &memory, MayBuild::Yes, &NO_STOP)
        .await
        .unwrap_err();
    assert!(why.starts_with("setup failed: ") && why.contains(NOT_WORKED_HERE), "{why}");

    update(root, ORG, PROJECT, |list| {
        report_in(list, 7, 1, "exactly 4 levels", "6 levels", DivergenceKind::Data, 1_700_000_000_000).map(|_| ())
    })
    .unwrap();
    let why = start_case(&mut b, &r, &shared_script(7), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(why.starts_with("needs a ruling: step 1:"), "{why}");

    assert_eq!(b.opened, 0);
    assert!(b.log.lock().unwrap().is_empty(), "{:?}", b.log.lock().unwrap());
}

/// The records the run found reach the steps through the start's data.
#[tokio::test]
async fn the_runs_records_reach_the_steps() {
    let r = setup_rig(vec![]);
    let mut b = pool(&r, 0);
    let records = found("Rating scale", Some("4"), "AUTOTEST Scale");
    let memory = RunMemory::default();
    let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
    let sc = script(1, None, json!([{ "step_number": 1, "actions": [check("{{record.Rating scale.id}}")] }]));
    let got = start_with(&mut b, &r, &sc, &data, &NO_STOP, &mut nothing_to_make_way).await.unwrap();
    assert_eq!(first_value(&got), json!("4"));
}

// ---- what a build refuses, and what it remembers ----------------------------

/// Writes a fixture file as it is, past the rules `save` checks.
fn write_fixture(root: &std::path::Path, f: &Fixture) {
    let dir = fixture_store::fixtures_dir(root, ORG, PROJECT);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.json", f.id)), serde_json::to_string(f).unwrap()).unwrap();
}

fn using(case_id: i32, ids: &[&str]) -> CaseScript {
    let actions: Vec<Value> = ids.iter().map(|id| check(&format!("{{{{fixture.{id}.cycle_id}}}}"))).collect();
    script(case_id, None, json!([{ "step_number": 1, "actions": actions }]))
}

/// The accounts `setup_rig` saves, and `sharer` with `password`.
fn with_sharer(root: &std::path::Path, password: Option<&str>) {
    let mut sharer = Account { key: SHARER.into(), ..account() };
    if let Some(p) = password {
        sharer.password = p.into();
    }
    save_accounts(root, &[account(), Account { key: ACCOUNT.into(), ..account() }, sharer]).unwrap();
}

fn shared_as(root: &std::path::Path, who: &str) {
    let mut f = fixture("shared");
    f.account = who.into();
    fixture_store::save(root, ORG, PROJECT, &f).unwrap();
}

async fn refused(r: &Rig, ids: &[&str]) -> String {
    let mut b = pool(r, 2);
    let why = start_case(&mut b, r, &using(1, ids), &RunMemory::default(), MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert_eq!(b.opened, 0, "{why}");
    assert!(b.log.lock().unwrap().is_empty(), "{why}");
    why
}

#[tokio::test]
async fn a_fixture_whose_records_would_lack_the_test_prefix_is_not_built() {
    let _slot = crate::serial::api_template_run();
    let r = build_rig(vec![]);
    let mut f = fixture("shared");
    f.creates[0].name = f.creates[0].id.clone();
    write_fixture(r.root.path(), &f);
    assert_eq!(
        refused(&r, &["shared"]).await,
        not_built_because(
            "Fixture shared",
            "what it names as created would not carry the test prefix - open it in API Templates and correct it"
        )
    );
}

/// Step 2 creates too, and nothing lists what it makes. With one fixture that
/// may be built beside it, that one is not built either.
#[tokio::test]
async fn a_fixture_that_makes_an_unlisted_record_is_not_built_and_nor_is_any_beside_it() {
    let _slot = crate::serial::api_template_run();
    let r = build_rig(vec![]);
    let mut f = fixture("zz");
    f.steps.push(f.steps[0].clone());
    fixture_store::save(r.root.path(), ORG, PROJECT, &f).unwrap();
    assert_eq!(
        refused(&r, &["shared", "zz"]).await,
        not_built_because(
            "Fixture zz",
            "step 2 makes a record it does not name for Clean up, so it must be run from API Templates"
        )
    );
}

#[tokio::test]
async fn nothing_is_built_when_a_later_fixture_would_be_refused() {
    let _slot = crate::serial::api_template_run();
    let r = build_rig(vec![]);
    let mut ghost = fixture("zz");
    ghost.account = "ghost".into();
    fixture_store::save(r.root.path(), ORG, PROJECT, &ghost).unwrap();
    let why = refused(&r, &["shared", "zz"]).await;
    assert!(why.starts_with(&not_built_because("Fixture zz", "")), "{why}");
}

/// Another run built the second fixture, or the environment stopped being a
/// test one, after the start was checked: each is looked at again before its
/// build. `way` for the first build is where that happens here.
#[tokio::test]
async fn each_build_looks_again_once_it_holds_the_slot() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    for built_elsewhere in [true, false] {
        let r = build_rig(vec![the_cycle(), answer(200, json!({ "cycleId": 275, "cycleName": "AUTOTEST cycle" }))]);
        let root = r.root.path().to_path_buf();
        fixture_store::save(&root, ORG, PROJECT, &fixture("zz")).unwrap();
        let mut b = pool(&r, 2);
        let (records, memory) = (RecordValues::default(), RunMemory::default());
        let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
        let mut way = |_: String| {
            if built_elsewhere {
                let run = FixtureRun {
                    at: "2026-10-05 10:00:00".into(),
                    ok: true,
                    failed_step: None,
                    detail: None,
                    outputs: [("cycle_id".to_string(), json!(55))].into(),
                };
                fixture_store::append_run(&root, ORG, PROJECT, "zz", run).unwrap();
            } else {
                set_test_environment(&root, false);
            }
            std::future::ready(())
        };
        let got = start_with(&mut b, &r, &using(1, &["shared", "zz"]), &data, &NO_STOP, &mut way).await;
        if built_elsewhere {
            let got = got.expect("the values that are there now are used");
            assert_eq!(got.built, vec!["Fixture shared"]);
            assert_eq!(serde_json::to_value(&got.script.steps).unwrap()[0]["actions"][1]["value"], json!("55"));
        } else {
            assert_eq!(got.map(|p| p.script), Err(not_built("Fixture zz")));
        }
        assert_eq!(b.opened, 1);
    }
}

/// The sentence says why in a few words: nothing the run captured, nothing
/// the application answered and no address.
#[tokio::test]
async fn a_failed_builds_sentence_carries_no_value_and_no_answer() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle(), answer(500, json!({ "error": "see https://hr.example.internal/x sekrit" }))]);
    let mut f = fixture("shared");
    f.steps.push(f.steps[0].clone());
    f.creates.push(Creates { kind: "cycle".into(), id: "{{steps.2.cycleId}}".into(), name: "{{steps.2.cycleName}}".into() });
    fixture_store::save(r.root.path(), ORG, PROJECT, &f).unwrap();
    let mut b = pool(&r, 1);
    let why = start_case(&mut b, &r, &shared_script(1), &RunMemory::default(), MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(why.starts_with(&not_built_because("Fixture shared", "step 2: failed at Cycle setup: ")), "{why}");
    for leaked in ["://", "sekrit", "274", "created", "AUTOTEST"] {
        assert!(!why.contains(leaked), "{leaked}: {why}");
    }
}

#[tokio::test]
async fn a_failed_sign_in_is_remembered_and_the_next_case_does_not_sign_in() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![]);
    with_sharer(r.root.path(), Some("wrong"));
    shared_as(r.root.path(), SHARER);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    let first = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(first.starts_with(&not_built_because("Fixture shared", "step 1: ")), "{first}");
    let second = start_case(&mut b, &r, &shared_script(2), &memory, MayBuild::Yes, &NO_STOP).await;
    assert_eq!(second.map(|p| p.script), Err(first));
    assert_eq!(b.opened, 1);
}

#[tokio::test]
async fn a_busy_account_is_not_remembered() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    with_sharer(r.root.path(), None);
    shared_as(r.root.path(), SHARER);
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    let mut b = pool(&r, 1);
    let memory = RunMemory::default();

    let held = lease::try_acquire(&env, SHARER, lease::Holder::Template).unwrap();
    let why = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert!(why.starts_with(&not_built_because("Fixture shared", "step 1: ")) && why.contains(SHARER), "{why}");
    assert_eq!(b.opened, 0);
    drop(held);

    let got = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.expect("tried again");
    assert_eq!(got.built, vec!["Fixture shared"]);
}

/// Stopped while a request is out and refused: the step ran, and nothing of
/// it is remembered.
#[tokio::test]
async fn a_stop_inside_a_step_is_not_remembered() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![answer(500, json!({ "error": "no" })), the_cycle()]);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    let cancel = Arc::new(AtomicBool::new(false));
    r.script.lock().unwrap().stop_on_fetch = Some(cancel.clone());
    let got = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &cancel).await;
    assert_eq!(got.map(|p| p.script), Err(STOPPED.to_string()));
    r.script.lock().unwrap().stop_on_fetch = None;
    let got = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.expect("tried again");
    assert_eq!(got.built, vec!["Fixture shared"]);
}

/// A Stop ends the wait for the account, and is heard again before the
/// browser opens and before it signs in.
#[tokio::test]
async fn a_stop_ends_a_builds_wait_and_nothing_signs_in() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![]);
    with_sharer(r.root.path(), None);
    shared_as(r.root.path(), SHARER);
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    let mut b = pool(&r, 1);
    let (records, memory) = (RecordValues::default(), RunMemory::default());
    let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
    let patient = v2_lib::browser::timing::Timing { lease_wait_ms: 60_000, ..quick() };
    let cancel = AtomicBool::new(false);

    let held = lease::try_acquire(&env, SHARER, lease::Holder::Template).unwrap();
    let sc = shared_script(1);
    let began = Instant::now();
    let mut way = nothing_to_make_way;
    let waiting = prepare_case_within(
        &mut b, r.root.path(), ORG, PROJECT, &sc, &data, &patient, &cancel, &mut way, RUN_LIMIT, &QUICK_PAUSES, CLOCK,
    );
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    };
    let (got, ()) = tokio::join!(waiting, stop);
    assert_eq!(got.map(|p| p.script).map_err(|not| not.why), Err(STOPPED.to_string()));
    assert!(began.elapsed() < std::time::Duration::from_secs(20), "the wait was not ended");
    assert_eq!(b.opened, 0);
    drop(held);

    // Stopped as the browser opens: it closes without going anywhere.
    let cancel = Arc::new(AtomicBool::new(false));
    b.stop_on_open = Some(cancel.clone());
    let got = start_with(&mut b, &r, &sc, &data, &cancel, &mut nothing_to_make_way).await;
    assert_eq!(got.map(|p| p.script), Err(STOPPED.to_string()));
    assert_eq!(*b.log.lock().unwrap(), vec!["open", "close"]);
    assert_eq!(r.script.lock().unwrap().navigated, "", "nothing signed in");
    assert!(!lease::is_held(&env, SHARER));
}

#[tokio::test]
async fn two_shared_fixtures_in_one_case_are_built_in_turn() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle(), answer(200, json!({ "cycleId": 275, "cycleName": "AUTOTEST cycle" }))]);
    fixture_store::save(r.root.path(), ORG, PROJECT, &fixture("zz")).unwrap();
    let mut b = pool(&r, 2);
    let got = start_case(&mut b, &r, &using(1, &["zz", "shared"]), &RunMemory::default(), MayBuild::Yes, &NO_STOP)
        .await
        .unwrap();
    assert_eq!(got.built, vec!["Fixture shared", "Fixture zz"]);
    let steps = serde_json::to_value(&got.script.steps).unwrap();
    assert_eq!((&steps[0]["actions"][0]["value"], &steps[0]["actions"][1]["value"]), (&json!("275"), &json!("274")));
    assert_eq!(b.opened, 2);
}

/// The fixture was built and its history could not give the values back.
#[tokio::test]
async fn a_build_whose_values_cannot_be_read_says_so() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    let history = fixture_store::fixture_runs_dir(r.root.path(), ORG, PROJECT).join("shared.runs.json");
    // A folder where the history file goes: it cannot be written or read.
    std::fs::create_dir_all(&history).unwrap();
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    let unread = Err("fixture Fixture shared was built in this run, but its values could not be read - see Settings, Logs".to_string());
    for case_id in [1, 2] {
        let got = start_case(&mut b, &r, &shared_script(case_id), &memory, MayBuild::Yes, &NO_STOP).await;
        assert_eq!(got.map(|p| p.script), unread);
    }
    assert_eq!(b.opened, 1);
}

// ---- builds through an unattended case's start -------------------------------

/// The browser the case before kept, signed in as `key` and holding it.
async fn kept_as(r: &Rig, key: &str) -> Option<KeptBrowser<App>> {
    let (inner, state) = common::stateful_app(false, None);
    state.signed_in.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut driver = App { inner, script: r.script.clone() };
    r.script.lock().unwrap().cookies = Some(json!([
        { "name": "sid", "value": "abc", "domain": "hr.example.internal", "path": "/", "httpOnly": true, "session": true }
    ]));
    let mut held = Held::new(lease::Holder::Case { run: String::new() }, quick().lease_wait());
    held.hold(r.root.path(), key).await.unwrap();
    let origins = v2_lib::autorun::recipe::load_effective_recipe(r.root.path(), ORG, PROJECT).unwrap().origins();
    held.note_sign_in(v2_lib::browser::session::cookie_print(&mut driver, &origins).await);
    Some(KeptBrowser {
        driver,
        lease: held,
        ended: Ended {
            account: Some(key.into()),
            proposed: "Passed".into(),
            stopped: false,
            signed_in_ok: true,
            script_signs_in: false,
            no_save: false,
        },
    })
}

async fn start_kept(
    b: &mut Pool,
    kept: &mut Option<KeptBrowser<App>>,
    r: &Rig,
    sc: &CaseScript,
) -> Result<Prepared, String> {
    let (records, memory) = (RecordValues::default(), RunMemory::default());
    let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
    prepare_case_kept(b, kept, r.root.path(), ORG, PROJECT, sc, &data, &quick(), &NO_STOP).await.map_err(|not| not.why)
}

#[tokio::test]
async fn a_build_of_the_kept_browsers_account_runs_in_it() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _l = crate::serial::account_leases();
    let r = build_rig(vec![the_cycle()]);
    let mut kept = kept_as(&r, ACCOUNT).await;
    let mut b = pool(&r, 0);
    let got = start_kept(&mut b, &mut kept, &r, &shared_script(1)).await.unwrap();
    assert_eq!(got.built, vec!["Fixture shared"]);
    assert!(kept.is_some());
    assert!(b.log.lock().unwrap().is_empty(), "no other browser was opened or closed");
}

#[tokio::test]
async fn a_build_of_another_account_closes_the_kept_browser_first() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _l = crate::serial::account_leases();
    let r = build_rig(vec![the_cycle()]);
    with_sharer(r.root.path(), None);
    shared_as(r.root.path(), SHARER);
    let mut kept = kept_as(&r, ACCOUNT).await;
    let mut b = pool(&r, 1);
    start_kept(&mut b, &mut kept, &r, &shared_script(1)).await.unwrap();
    assert!(kept.is_none());
    assert_eq!(*b.log.lock().unwrap(), vec!["close", "open", "close"]);
}

#[tokio::test]
async fn a_build_that_fails_in_the_kept_browser_closes_it() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _l = crate::serial::account_leases();
    let r = build_rig(vec![answer(500, json!({ "error": "no" }))]);
    let mut kept = kept_as(&r, ACCOUNT).await;
    let mut b = pool(&r, 0);
    start_kept(&mut b, &mut kept, &r, &shared_script(1)).await.unwrap_err();
    assert!(kept.is_none());
    assert_eq!(*b.log.lock().unwrap(), vec!["close"]);
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    assert!(!lease::is_held(&env, ACCOUNT));
}

#[tokio::test]
async fn two_builds_and_the_cases_own_setup_share_the_kept_browser() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _held = crate::serial::held_browsers();
    let _l = crate::serial::account_leases();
    let cycle = |id: i32| answer(200, json!({ "cycleId": id, "cycleName": "AUTOTEST cycle" }));
    let r = build_rig(vec![cycle(1), cycle(2), cycle(3)]);
    fixture_store::save(r.root.path(), ORG, PROJECT, &fixture("zz")).unwrap();
    let sc = script(
        1,
        Some("own"),
        json!([{ "step_number": 1, "actions": [
            check("{{fixture.shared.cycle_id}} {{fixture.zz.cycle_id}} {{setup.cycle_id}}")
        ] }]),
    );
    let mut kept = kept_as(&r, ACCOUNT).await;
    let mut b = pool(&r, 0);
    let got = start_kept(&mut b, &mut kept, &r, &sc).await.unwrap();
    assert_eq!(first_value(&got), json!("1 2 3"));
    assert_eq!(got.built, vec!["Fixture shared", "Fixture zz"]);
    assert!(kept.is_some());
    assert!(b.log.lock().unwrap().is_empty());
}

/// The case's own setup, stopped while it waits for its account, says what a
/// stopped setup always said.
#[tokio::test]
async fn a_stopped_setup_waiting_for_its_account_keeps_its_sentence() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![]);
    let env = v2_lib::environments::active_id(r.root.path()).unwrap();
    let mut b = pool(&r, 0);
    let patient = v2_lib::browser::timing::Timing { lease_wait_ms: 60_000, ..quick() };
    let cancel = AtomicBool::new(false);
    let held = lease::try_acquire(&env, ACCOUNT, lease::Holder::Template).unwrap();
    let (sc, data) = (setup_script(1), CaseData::none());
    let mut way = nothing_to_make_way;
    let waiting = prepare_case_within(
        &mut b, r.root.path(), ORG, PROJECT, &sc, &data, &patient, &cancel, &mut way, RUN_LIMIT, &QUICK_PAUSES, CLOCK,
    );
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    };
    let (got, ()) = tokio::join!(waiting, stop);
    assert_eq!(got.map(|p| p.script).map_err(|not| not.why), Err("setup failed: the run was stopped".to_string()));
    assert_eq!(own_here(&r), Here::Unconfirmed, "a stop says nothing about the fixture");
    drop(held);
}

/// A shared fixture never built is built by each of the three starts, and
/// each says so.
#[tokio::test]
async fn each_start_builds_a_shared_fixture_and_names_it() {
    let _claims = crate::serial::autorun();
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let _leases = crate::serial::account_leases();
    let named = vec!["Fixture shared".to_string()];
    let ready = |case_id: i32| {
        let r = build_rig(vec![the_cycle(), answer(200, json!({ "cycleId": 275, "cycleName": "AUTOTEST cycle" }))]);
        let sc = admin_case(r.root.path(), case_id, json!([
            { "step_number": 1, "actions": [check("{{fixture.shared.cycle_id}}")] },
            { "step_number": 2, "actions": [check("{{fixture.shared.cycle_id}}")] }
        ]));
        store::save_script(r.root.path(), &sc).unwrap();
        r
    };

    // Unattended.
    let r = ready(31);
    let mut b = pool(&r, 2);
    let mut run = v2_lib::autorun::LocalRun {
        video_unavailable: false,
        changed_cases: vec![],
        suite: None,
        id: "run-shared".into(),
        pbi_id: 42,
        started_at: "1700000000000".into(),
        cases: vec![],
        mode: "unattended".into(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    let cases = [(31, "case 31".to_string())];
    v2_lib::autorun::replay::run_selection(&mut b, r.root.path(), ORG, PROJECT, &mut run, &cases, &quick(), &NO_STOP, &mut |_| {})
        .await
        .unwrap();
    assert_eq!(run.cases[0].built, named, "{:?}", run.cases[0]);

    // Watched.
    let r = ready(32);
    let mut b = pool(&r, 1);
    let check = v2_lib::commands::autorun::supervised_setup(
        &mut b,
        || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff },
        r.root.path(),
        ORG,
        PROJECT,
        32,
        &quick(),
        &NO_STOP,
        SHORT_STEP,
        &QUICK_PAUSES,
    )
    .await;
    assert_eq!(check.built, named, "{check:?}");

    // Replay to a step.
    let r = ready(33);
    let mut b = pool(&r, 1);
    let (mut d, _app) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let request = ReplayRequest { case_id: 33, step: 2, db_read_access: false };
    let (mut account, mut held, mut guarded, state) = (None, Held::supervised(), None, ReplayState::new());
    let end = replay_to_checked(
        &mut d, &mut b, r.root.path(), ORG, PROJECT, &request, &mut account, &mut held, &mut guarded, true, &quick(),
        &state, || -> PreconditionDb<NoDb> { PreconditionDb::ReadingOff }, |_, _| {},
    )
    .await;
    assert_eq!(state.built(), named, "{end:?}");
}

/// After a wait for the network, a sign-in that failed is tried again; a
/// build that sent a request is not.
#[tokio::test]
async fn a_network_wait_forgets_only_a_build_that_sent_nothing() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![]);
    with_sharer(r.root.path(), Some("wrong"));
    shared_as(r.root.path(), SHARER);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    memory.network_back();
    start_case(&mut b, &r, &shared_script(2), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert_eq!(b.opened, 2, "it signs in again");

    let r = build_rig(vec![answer(500, json!({ "error": "no" })), the_cycle()]);
    let mut b = pool(&r, 2);
    let memory = RunMemory::default();
    let first = start_case(&mut b, &r, &shared_script(1), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    memory.network_back();
    let second = start_case(&mut b, &r, &shared_script(2), &memory, MayBuild::Yes, &NO_STOP).await.unwrap_err();
    assert_eq!(second, first);
    assert_eq!(b.opened, 1);
}

/// What a shared build made and could not list is said on the case.
#[tokio::test]
async fn a_shared_build_that_cannot_list_what_it_made_says_so() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let r = build_rig(vec![the_cycle()]);
    std::fs::create_dir_all(test_made::path(r.root.path())).unwrap();
    let mut b = pool(&r, 1);
    let records = RecordValues::default();
    let memory = RunMemory::default();
    let data = CaseData { records: &records, memory: &memory, may: MayBuild::Yes };
    let mut way = nothing_to_make_way;
    let got = prepare_case_within(
        &mut b, r.root.path(), ORG, PROJECT, &shared_script(1), &data, &quick(), &NO_STOP, &mut way, RUN_LIMIT,
        &QUICK_PAUSES, CLOCK,
    )
    .await
    .expect("the case still starts");
    assert_eq!(got.not_listed, vec!["Fixture shared".to_string()]);
}

/// A case that must not save has its shared fixture built too, in the
/// build's own browser; the case's own save is still stopped.
#[tokio::test]
async fn a_case_that_must_not_save_has_its_shared_fixture_built_and_is_still_stopped_from_saving() {
    let _slot = crate::serial::api_template_run();
    let _act = crate::serial::activity_log();
    let mut r = build_rig(vec![the_cycle()]);
    let mut sc = shared_script(1);
    sc.no_save = true;
    store::save_script(r.root.path(), &sc).unwrap();
    let mut page = case_page(&["274"]);
    page.saves_when.push((
        Box::new(|method, params| method == "Runtime.callFunctionOn" && params["arguments"][0]["value"] == "274"),
        "POST".into(),
        "https://hr.example.internal/hr/cycle/save".into(),
    ));

    let mut browsers = ordered(&mut r, page);
    let run = run_one(&r, &mut browsers, 1).await;

    let case = &run.cases[0];
    assert_eq!(case.built, ["Fixture shared"], "{case:?}");
    assert_eq!(case.proposed, "Failed", "{case:?}");
    let said = case.reason.strip_prefix("step 1: ").unwrap_or_default();
    assert!(v2_lib::browser::save_guard::is_blocked(said), "{}", case.reason);
    assert_eq!(
        *browsers.events.lock().unwrap(),
        vec!["setup opened", "setup closed", "case opened, setup account leased: false", "case closed"]
    );
}
