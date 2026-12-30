//! `needs_build`: a case whose needed record is missing has it built, in a
//! browser of its own, by the saved setup's actions, before it signs in.

use crate::common::{self, quick, stateful_app, ScriptedDriver};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use v2_lib::api_templates::gate::StageDb;
use v2_lib::autorun::accounts::{save_accounts, Account};
use v2_lib::autorun::cleanup::{self, CleanupQuery, SETUP_MADE};
use v2_lib::autorun::kept_browser::{Ended, KeptBrowser};
use v2_lib::autorun::lease::{self, Held, Holder};
use v2_lib::autorun::nav::{save_nav, ModulePath, NavFile};
use v2_lib::autorun::needs_build::{ready_case, MayBuild, Ready, NOT_A_TEST_ENVIRONMENT, STOPPED};
use v2_lib::autorun::needs_records::{RunMemory, DID_NOT_ANSWER, NEED_DB, NOT_CHECKED};
use v2_lib::autorun::preconditions::{PreconditionDb, NEED_DB as PRE_NEED_DB};
use v2_lib::autorun::replay::Browsers;
use v2_lib::autorun::setup_find::FoundRecord;
use v2_lib::browser::timing::Timing;
use v2_lib::autorun::{test_made, CaseScript};
use v2_lib::browser::net_capture::NetCapture;
use v2_lib::browser::net_record::NetRecord;
use v2_lib::browser::cdp::Event;

pub(crate) const ORG: &str = "acme";
pub(crate) const PROJECT: &str = "Web";
pub(crate) const BUILDER: &str = "build-builder";
pub(crate) const RUNNER: &str = "build-runner";
const SCRIPTED: &str = "build-script";
const RUN: &str = "run-1";
const SUFFIX: &str = " - what it made may still be there and is not on the Clean up list";
pub(crate) const EMPTY: &str = "Id\tName\n--\t----\n\n(0 rows affected)\n";

pub(crate) fn row(id: &str, name: &str) -> String {
    format!("Id\tName\n--\t----\n{id}\t{name}\n\n(1 rows affected)\n")
}

/// The record the setup's create is named for.
pub(crate) fn found_rows() -> String {
    row("12", "AUTOTEST Rating")
}

/// Answers each read with the next of `answers`; the last one repeats.
pub(crate) struct Seq {
    pub(crate) answers: Mutex<VecDeque<Result<String, String>>>,
    pub(crate) asked: AtomicUsize,
}

impl StageDb for Seq {
    fn label(&self) -> String {
        "fake".into()
    }
    async fn read(&self, _sql: &str) -> Result<bool, String> {
        Ok(false)
    }
    async fn select(&self, _sql: &str) -> Result<String, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let mut a = self.answers.lock().unwrap();
        if a.len() > 1 {
            a.pop_front().unwrap()
        } else {
            a.front().cloned().unwrap()
        }
    }
}

/// The cases here have no database step of their own.
impl v2_lib::autorun::db_check::DbRows for Seq {
    fn select<'a>(
        &'a self,
        _sql: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(async { Err("no rows to read".to_string()) })
    }
}

pub(crate) fn db(answers: &[&str]) -> PreconditionDb<Seq> {
    db_of(answers.iter().map(|a| Ok(a.to_string())).collect())
}

pub(crate) fn db_of(answers: Vec<Result<String, String>>) -> PreconditionDb<Seq> {
    PreconditionDb::Ready(Seq { answers: Mutex::new(answers.into()), asked: AtomicUsize::new(0) })
}

pub(crate) struct Fake {
    pub(crate) queue: VecDeque<ScriptedDriver>,
    pub(crate) opened: usize,
    pub(crate) closed: Vec<ScriptedDriver>,
}

impl Fake {
    pub(crate) fn with(drivers: Vec<ScriptedDriver>) -> Self {
        Fake { queue: drivers.into(), opened: 0, closed: vec![] }
    }
    pub(crate) fn none() -> Self {
        Fake::with(vec![])
    }
}

impl Browsers for Fake {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<Self::D, String> {
        self.opened += 1;
        self.queue.pop_front().ok_or_else(|| "Edge is not installed".to_string())
    }
    async fn close(&mut self, d: Self::D) {
        self.closed.push(d);
    }
}

pub(crate) fn app() -> ScriptedDriver {
    stateful_app(false, None).0
}

pub(crate) fn typed(d: &ScriptedDriver) -> Vec<String> {
    d.calls_to("Input.insertText").iter().filter_map(|p| p["text"].as_str().map(str::to_string)).collect()
}

pub(crate) fn setup(name: &str, account: Option<&str>, actions: Value) -> Value {
    let mut v = json!({
        "name": name, "description": "d",
        "inputs": [{ "name": "scale_name", "description": "d", "unique": true, "names_the_record": true }],
        "actions": actions,
        "find": { "database": { "sql": "SELECT Id, Name FROM dbo.Scale WHERE Name LIKE {prefix} + N'%'",
                                "id_column": "Id", "name_column": "Name" } },
        "creates": [{ "kind": "scale", "name": "AUTOTEST Rating", "request": "POST /hr/scale/save", "id_at": "/data/Id" }],
        "returns": 0, "version": 1, "changes": 0, "saved_at": 1
    });
    if let Some(a) = account {
        v["account"] = json!(a);
    }
    v
}

pub(crate) fn actions() -> Value {
    json!([
        { "kind": "fill", "selector": { "css": "#name" }, "value": "{{scale_name}}" },
        { "kind": "click", "selector": { "css": "#save" } }
    ])
}

pub(crate) fn save_setups(root: &Path, setups: &[Value]) {
    std::fs::create_dir_all(root.join("projects")).unwrap();
    std::fs::write(
        v2_lib::autorun::setups::setups_path(root, ORG, PROJECT),
        json!({ "setups": setups }).to_string(),
    )
    .unwrap();
}

pub(crate) fn set_test_environment(root: &Path, on: bool) {
    v2_lib::environments::load_or_init(root, None).unwrap();
    let mut env = v2_lib::environments::active(root).unwrap();
    env.test_environment = on;
    let db = env.db_id.clone();
    v2_lib::environments::save_env(root, env, &[db]).unwrap();
}

/// A project on a test environment with the sign-in recipe, three accounts
/// and one setup, "Rating scale", recorded as `BUILDER`.
pub(crate) fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    set_test_environment(root, true);
    v2_lib::autorun::recipe::save_recipe(root, ORG, PROJECT, &common::recipe()).unwrap();
    let account = |key: &str, user: &str| Account {
        key: key.into(),
        username: user.into(),
        ..common::account()
    };
    save_accounts(root, &[account(BUILDER, "bee"), account(RUNNER, "ray"), account(SCRIPTED, "sam")]).unwrap();
    save_setups(root, &[setup("Rating scale", Some(BUILDER), actions())]);
    dir
}

fn script(extra: Value) -> CaseScript {
    let mut v = json!({
        "case_id": 7, "title": "t",
        "needs_records": [{ "setup": "Rating scale", "why": "the AUTOTEST rating scale" }],
        "steps": [{ "step_number": 1, "actions": [] }]
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

#[allow(clippy::too_many_arguments)]
async fn ready_with(
    root: &Path,
    b: &mut Fake,
    db: &PreconditionDb<Seq>,
    script: &CaseScript,
    run_account: Option<&str>,
    may: MayBuild,
    memory: &RunMemory,
    timing: &Timing,
    cancel: &AtomicBool,
) -> Ready {
    let mut way = |_key: String| std::future::ready(());
    ready_case(b, None, db, root, ORG, PROJECT, script, run_account, RUN, may, memory, timing, cancel, &mut way).await
}

async fn ready(root: &Path, b: &mut Fake, db: &PreconditionDb<Seq>, script: &CaseScript, memory: &RunMemory) -> Ready {
    let cancel = AtomicBool::new(false);
    ready_with(root, b, db, script, None, MayBuild::Yes, memory, &quick(), &cancel).await
}

pub(crate) fn free(root: &Path, key: &str) -> bool {
    let env = v2_lib::environments::active(root).unwrap().id;
    lease::try_acquire(&env, key, Holder::Setup).is_ok()
}

fn blocked(r: &Ready) -> &str {
    r.check.blocked.as_deref().expect("blocked")
}

const NOT_THERE: &str = "the case needs the AUTOTEST rating scale (setup \"Rating scale\"), which is not there - run_setup Rating scale builds it";

#[tokio::test]
async fn a_found_record_opens_no_browser_and_is_kept() {
    let dir = project();
    let mut b = Fake::none();
    let r = ready(dir.path(), &mut b, &db(&[&found_rows()]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    assert!(r.check.built.is_empty());
    assert_eq!(
        r.records.get("rating scale"),
        Some(&FoundRecord { id: Some("12".into()), name: "AUTOTEST Rating".into() })
    );
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn a_missing_record_is_built_as_the_setups_account_and_listed() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let mut b = Fake::with(vec![app()]);
    // The browser the case before kept is closed first, and the watched one
    // is told before the sign-in.
    let env = v2_lib::environments::active(root).unwrap().id;
    let mut held = Held::new(Holder::Case { run: String::new() }, quick().lease_wait());
    held.hold(root, BUILDER).await.unwrap();
    let mut kept = Some(KeptBrowser {
        driver: app(),
        lease: held,
        ended: Ended {
            account: Some(BUILDER.into()),
            proposed: "Passed".into(),
            stopped: false,
            signed_in_ok: true,
            script_signs_in: false,
            no_save: false,
        },
    });
    let told = Arc::new(Mutex::new(Vec::new()));
    let seen = told.clone();
    let mut way = move |key: String| {
        seen.lock().unwrap().push(key);
        std::future::ready(())
    };
    let cancel = AtomicBool::new(false);
    let r = ready_case(
        &mut b,
        Some(&mut kept),
        &db(&[EMPTY, EMPTY, &found_rows()]),
        root,
        ORG,
        PROJECT,
        &script(json!({})),
        Some(RUNNER),
        RUN,
        MayBuild::Yes,
        &RunMemory::default(),
        &quick(),
        &cancel,
        &mut way,
    )
    .await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(r.check.built, vec!["Rating scale".to_string()]);
    assert_eq!(r.records.get("Rating scale").unwrap().id.as_deref(), Some("12"));
    assert!(kept.is_none());
    assert_eq!(*told.lock().unwrap(), vec![BUILDER.to_string()]);
    assert_eq!(b.opened, 1);
    assert_eq!(b.closed.len(), 2, "the kept one and the build's own");
    let used = typed(&b.closed[1]);
    assert!(used.contains(&"bee".to_string()), "{used:?}");
    assert!(used.iter().any(|t| t.starts_with("AUTOTEST")), "the fresh name was typed: {used:?}");
    assert_eq!(b.closed[1].capture_started, 1);
    assert!(lease::try_acquire(&env, BUILDER, Holder::Setup).is_ok());
    // No capture on this driver: the id the find gave is listed.
    let made = test_made::list(root);
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!((made[0].kind.as_str(), made[0].id.as_str()), ("scale", "12"));
    assert_eq!(made[0].fixture, SETUP_MADE);
    assert_eq!(made[0].case_id, Some(7));
    assert_eq!(made[0].status, test_made::PRESENT);
    assert_eq!(made[0].environment, env);
    let used_at = v2_lib::autorun::setups::load_setups(root, ORG, PROJECT).unwrap().setups[0].last_used_at;
    assert!(used_at > 0);
}

/// A capture holding one save and the JSON it answered with.
fn capture_with_save(path: &str, answer: &str) -> NetCapture {
    capture_dated(path, answer, 3600)
}

/// `capture_with_save` for a save sent `from_now` seconds from now.
fn capture_dated(path: &str, answer: &str, from_now: i64) -> NetCapture {
    const SITE: &str = "https://hr.example.internal";
    let page = format!("{SITE}/hr/scale");
    let mut cap = NetCapture::default();
    cap.set_app_site(Some(&format!("{SITE}/")));
    cap.confirm_app_site(&format!("{SITE}/hr/home"));
    let mut rec = NetRecord::default();
    let wall = ((v2_lib::autorun::sessions::now_ms() / 1000) as i64 + from_now) as f64;
    let mut feed = |method: &str, params: Value| {
        let e = Event { method: method.to_string(), params };
        rec.observe(&e);
        cap.observe("S-main", "main", &page, &e, &rec);
    };
    feed(
        "Network.requestWillBeSent",
        json!({ "requestId": "r1", "type": "XHR", "documentURL": page, "timestamp": 100.0, "wallTime": wall,
                "request": { "url": format!("{SITE}{path}"), "method": "POST", "headers": {},
                             "postData": "Name=x", "hasPostData": true } }),
    );
    feed(
        "Network.responseReceived",
        json!({ "requestId": "r1", "type": "XHR",
                "response": { "status": 200, "mimeType": "application/json", "headers": {} } }),
    );
    feed("Network.loadingFinished", json!({ "requestId": "r1", "timestamp": 100.25, "encodedDataLength": 40 }));
    while let Some(read) = cap.next_read() {
        cap.answered(&read, Some(&json!({ "body": answer, "base64Encoded": false })));
    }
    cap
}

#[tokio::test]
async fn only_the_second_missing_record_is_built() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(root, &[setup("Rating scale", Some(BUILDER), actions()), setup("Grade band", Some(BUILDER), actions())]);
    let s = script(json!({ "needs_records": [
        { "setup": "Rating scale", "why": "a" }, { "setup": "Grade band", "why": "b" }
    ] }));
    let cap = capture_with_save("/hr/scale/save", r#"{"data":{"Id":301}}"#);
    let mut b = Fake::with(vec![app().with_capture(cap)]);
    let r = ready(root, &mut b, &db(&[&found_rows(), EMPTY, EMPTY, &found_rows()]), &s, &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(r.check.built, vec!["Grade band".to_string()]);
    assert!(r.records.get("Rating scale").is_some() && r.records.get("Grade band").is_some());
    assert_eq!(b.opened, 1);
    // The save's own id, from the capture.
    assert_eq!(test_made::list(root).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["301"]);
}

#[tokio::test]
async fn a_record_built_this_run_and_gone_again_is_not_built_twice() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let mut b = Fake::with(vec![app(), app()]);
    let db = db(&[EMPTY, EMPTY, &found_rows(), EMPTY]);
    let memory = RunMemory::default();
    let s = script(json!({}));
    assert_eq!(ready(dir.path(), &mut b, &db, &s, &memory).await.check.blocked, None);
    let r = ready(dir.path(), &mut b, &db, &s, &memory).await;
    assert_eq!(
        blocked(&r),
        "the case needs the AUTOTEST rating scale (setup \"Rating scale\"), which this run built and which is no longer there"
    );
    assert_eq!(b.opened, 1);
}

/// Must not save is about what the case does. Its data is built first, in a
/// browser of its own that nothing guards.
#[tokio::test]
async fn a_case_that_must_not_save_has_its_record_built() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let no_save = script(json!({ "no_save": true }));
    let mut b = Fake::with(vec![app()]);
    let r = ready(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &no_save, &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(r.check.built, ["Rating scale"]);
    assert_eq!((b.opened, b.closed.len()), (1, 1));
    assert!(b.closed[0].calls_to("Fetch.enable").is_empty());
}

#[tokio::test]
async fn nothing_is_built_where_it_may_not_be() {
    let dir = project();
    let root = dir.path();
    let s = script(json!({}));
    let memory = RunMemory::default();
    let mut b = Fake::none();

    let cancel = AtomicBool::new(false);
    let r = ready_with(root, &mut b, &db(&[EMPTY]), &s, None, MayBuild::No("the replay is guarded"), &memory, &quick(), &cancel).await;
    assert_eq!(blocked(&r), format!("{NOT_THERE}; the replay is guarded"));

    set_test_environment(root, false);
    let r = ready(root, &mut b, &db(&[EMPTY]), &s, &memory).await;
    assert_eq!(blocked(&r), format!("{NOT_THERE}; {NOT_A_TEST_ENVIRONMENT}"));
    // A case that must not save is refused for the environment alone.
    let no_save = script(json!({ "no_save": true }));
    let r = ready(root, &mut b, &db(&[EMPTY]), &no_save, &memory).await;
    assert_eq!(blocked(&r), format!("{NOT_THERE}; {NOT_A_TEST_ENVIRONMENT}"));
    set_test_environment(root, true);

    let r = ready(root, &mut b, &db_of(vec![Err("TCP Provider: No connection could be made".into())]), &s, &RunMemory::default()).await;
    assert_eq!(blocked(&r), DID_NOT_ANSWER);

    let off: PreconditionDb<Seq> = PreconditionDb::ReadingOff;
    let r = ready(root, &mut b, &off, &s, &memory).await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(r.check.notice.as_deref(), Some(NOT_CHECKED));

    let none: PreconditionDb<Seq> = PreconditionDb::Missing(PRE_NEED_DB.into());
    let r = ready(root, &mut b, &none, &s, &memory).await;
    assert_eq!(blocked(&r), NEED_DB);

    assert_eq!(b.opened, 0);
    assert!(test_made::list(root).is_empty());
}

#[tokio::test]
async fn database_off_blocks_a_case_that_uses_the_record() {
    let dir = project();
    let s = script(json!({ "steps": [{ "step_number": 1, "actions": [
        { "kind": "check_text", "value": "{{record.Rating scale.name}}" }
    ] }] }));
    let off: PreconditionDb<Seq> = PreconditionDb::ReadingOff;
    let mut b = Fake::none();
    let r = ready(dir.path(), &mut b, &off, &s, &RunMemory::default()).await;
    assert_eq!(
        blocked(&r),
        "the case uses the record of setup \"Rating scale\", and records cannot be looked for while Database Access is off"
    );
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn a_precondition_that_is_not_met_says_it_cannot_be_built() {
    let dir = project();
    let root = dir.path();
    v2_lib::api_templates::flow_store::save(root, ORG, PROJECT, &serde_json::from_value(common::cycle_flow_json()).unwrap())
        .unwrap();
    let s = script(json!({ "preconditions": [{ "flow": "pms-performance-cycle", "stage": "setup", "value": 11171 }] }));
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &s, &RunMemory::default()).await;
    assert_eq!(
        blocked(&r),
        "precondition not met: Cycle setup for 11171 (Performance cycle wizard). A new record gets a new id, so this value cannot be built: give the script a setup"
    );
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn an_action_that_fails_after_the_save_leaves_the_record_listed_and_is_not_tried_again() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(
        root,
        &[setup(
            "Rating scale",
            Some(BUILDER),
            json!([
                { "kind": "click", "selector": { "css": "#save" } },
                { "kind": "click", "selector": { "css": "#missing" } }
            ]),
        )],
    );
    let cap = capture_with_save("/hr/scale/save", r#"{"data":{"Id":301}}"#);
    let mut b = Fake::with(vec![stateful_app(false, Some("#missing")).0.with_capture(cap), app()]);
    let memory = RunMemory::default();
    let db = db(&[EMPTY, EMPTY, &found_rows()]);
    let s = script(json!({}));
    let r = ready(root, &mut b, &db, &s, &memory).await;
    let said = blocked(&r).to_string();
    // By number and kind only: the action's own words can quote a value.
    assert_eq!(said, "the record could not be built: setup \"Rating scale\" stopped at action 2 (click)");
    assert!(!said.contains("://") && !said.contains(SUFFIX), "{said}");
    assert_eq!(b.closed.len(), 1);
    assert!(free(root, BUILDER));
    let made = test_made::list(root);
    assert_eq!(made.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["301"], "{made:?}");

    let r = ready(root, &mut b, &db, &s, &memory).await;
    assert_eq!(blocked(&r), said);
    assert_eq!(b.opened, 1);
    let PreconditionDb::Ready(inner) = &db else { unreachable!() };
    assert_eq!(inner.asked.load(Ordering::SeqCst), 2, "the second case did not look");
}

#[tokio::test]
async fn a_record_still_missing_after_a_clean_run_blocks() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let mut b = Fake::with(vec![app()]);
    let r = ready(dir.path(), &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(
        blocked(&r),
        format!("the record could not be built: setup \"Rating scale\" ran, but its record is still not there{SUFFIX}")
    );
    assert!(r.check.built.is_empty());
    assert_eq!(b.closed.len(), 1);
}

#[tokio::test]
async fn a_record_outside_the_prefix_is_refused_before_anything_opens() {
    let dir = project();
    let root = dir.path();
    let mut bad = setup("Rating scale", Some(BUILDER), actions());
    bad["creates"][0]["name"] = json!("Annual");
    save_setups(root, &[bad]);
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(
        blocked(&r),
        "the record could not be built: what setup \"Rating scale\" makes is not named with the test prefix"
    );
    assert_eq!(b.opened, 0);
    assert!(test_made::list(root).is_empty());
}

#[tokio::test]
async fn an_old_setup_uses_the_runs_account_then_the_scripts() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(root, &[setup("Rating scale", None, actions())]);
    let cancel = AtomicBool::new(false);

    let mut b = Fake::with(vec![app()]);
    let s = script(json!({ "account": SCRIPTED }));
    let r = ready_with(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &s, Some(RUNNER), MayBuild::Yes, &RunMemory::default(), &quick(), &cancel).await;
    assert_eq!(r.check.blocked, None);
    assert!(typed(&b.closed[0]).contains(&"ray".to_string()));

    let mut b = Fake::with(vec![app()]);
    let r = ready_with(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &s, None, MayBuild::Yes, &RunMemory::default(), &quick(), &cancel).await;
    assert_eq!(r.check.blocked, None);
    assert!(typed(&b.closed[0]).contains(&"sam".to_string()));

    let mut b = Fake::none();
    let r = ready_with(root, &mut b, &db(&[EMPTY]), &script(json!({})), None, MayBuild::Yes, &RunMemory::default(), &quick(), &cancel).await;
    assert_eq!(blocked(&r), "the record could not be built: setup \"Rating scale\" has no account to sign in as");
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn an_input_with_no_value_is_named() {
    let dir = project();
    let root = dir.path();
    let mut s = setup("Rating scale", Some(BUILDER), actions());
    s["inputs"][0] = json!({ "name": "scale_name", "description": "d" });
    save_setups(root, &[s]);
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(blocked(&r), "the record could not be built: Rating scale needs a value for scale_name");
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn a_hand_edited_address_outside_the_recipe_is_refused_before_a_browser_opens() {
    let dir = project();
    let root = dir.path();
    save_setups(
        root,
        &[setup("Rating scale", Some(BUILDER), json!([{ "kind": "navigate", "url": "https://elsewhere.example/x?t=1" }]))],
    );
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    let said = blocked(&r);
    assert!(said.starts_with("the record could not be built: setup \"Rating scale\" needs saving again"), "{said}");
    assert!(!said.contains("elsewhere"), "{said}");
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn a_stop_while_waiting_for_the_account_opens_nothing_and_is_not_remembered() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let env = v2_lib::environments::active(root).unwrap().id;
    let other = lease::try_acquire(&env, BUILDER, Holder::Case { run: "other".into() }).unwrap();
    let cancel = AtomicBool::new(false);
    let slow = Timing { lease_wait_ms: 20_000, ..quick() };
    let memory = RunMemory::default();
    let mut b = Fake::with(vec![app()]);
    let db = db(&[EMPTY, EMPTY, EMPTY, &found_rows()]);
    let s = script(json!({}));
    let began = std::time::Instant::now();
    let (r, ()) = tokio::join!(
        ready_with(root, &mut b, &db, &s, None, MayBuild::Yes, &memory, &slow, &cancel),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            cancel.store(true, Ordering::SeqCst);
        }
    );
    assert!(began.elapsed().as_secs() < 10);
    assert!(r.check.blocked.is_some());
    assert_eq!(b.opened, 0);
    drop(other);
    // Not remembered as failed: the next ask builds.
    let r = ready(root, &mut b, &db, &s, &memory).await;
    assert_eq!(r.check.blocked, None, "{:?}", r.check);
    assert_eq!(b.opened, 1);
}

#[tokio::test]
async fn a_stop_between_actions_closes_the_browser_and_is_not_remembered() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(
        root,
        &[setup(
            "Rating scale",
            Some(BUILDER),
            json!([
                { "kind": "click", "selector": { "css": "#a" } },
                { "kind": "click", "selector": { "css": "#b" } }
            ]),
        )],
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (d, state) = stateful_app(false, None);
    // The sign-in's click is the first release; the setup's first is the second.
    let (stop, releases) = (cancel.clone(), Arc::new(AtomicUsize::new(0)));
    let d = d.answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && releases.fetch_add(1, Ordering::SeqCst) == 1 {
            stop.store(true, Ordering::SeqCst);
        }
        None
    });
    let mut b = Fake::with(vec![d, app()]);
    let memory = RunMemory::default();
    let db = db(&[EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, &found_rows()]);
    let s = script(json!({}));
    let r = ready_with(root, &mut b, &db, &s, None, MayBuild::Yes, &memory, &quick(), &cancel).await;
    assert!(r.check.blocked.is_some());
    assert_eq!(state.clicks.load(Ordering::SeqCst), 2, "the second action never ran");
    assert_eq!(b.closed.len(), 1);
    assert!(free(root, BUILDER));
    let r = ready(root, &mut b, &db, &s, &memory).await;
    assert_eq!(r.check.blocked, None, "{:?}", r.check);
}

#[tokio::test]
async fn what_a_build_made_is_cleaned_up_like_a_fixtures_and_is_no_explore_sessions() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let mut b = Fake::with(vec![app()]);
    let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    let env = v2_lib::environments::active(root).unwrap();
    let t: v2_lib::api_templates::ApiTemplate = serde_json::from_value(json!({
        "id": "del-scale", "title": "Delete a scale", "module": "PMS", "effect": "delete", "deletes_kind": "scale",
        "description": "d", "sources": ["x:1"], "antiforgery": { "page": "/hr/scale" },
        "params": [ { "name": "id", "type": "string", "required": true } ],
        "steps": [ { "name": "Delete", "method": "POST", "path": "/hr/scale/delete", "form": { "Id": "{{id}}" } } ],
        "outputs": [],
        "proven": { "at": "2026-10-01 09:00:00", "origin": "https://hr.example.internal", "account": BUILDER,
                    "outputs": {}, "environment": env.name }
    }))
    .unwrap();
    let beside = v2_lib::autorun::roots::env_root_beside(root, &env.id);
    v2_lib::api_templates::store::save(&beside, ORG, PROJECT, &t).unwrap();
    let query = CleanupQuery { environment: env.id.clone(), prefix: "AUTOTEST".into(), older_than_days: 1 };
    let later = chrono::Utc::now() + chrono::Duration::days(2);
    let lines = cleanup::preview(root, ORG, PROJECT, &query, later).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].deletable, "{lines:?}");

    let made = &test_made::list(root)[0];
    assert_eq!(
        cleanup::undo_plan(root, ORG, PROJECT, &made.run_id, &[made.id.clone()], None).unwrap_err(),
        cleanup::NOT_A_SESSION
    );
    let session = "20261229-101500-abc";
    assert_eq!(
        cleanup::undo_plan(root, ORG, PROJECT, session, &[made.id.clone()], None).unwrap_err(),
        cleanup::not_this_sessions(&made.id)
    );
}

fn listed(root: &Path) -> Vec<String> {
    test_made::list(root).into_iter().map(|e| e.id).collect()
}

/// The stop lands on the save click itself, and the save's answer after it.
#[tokio::test]
async fn a_stop_just_after_the_save_still_lists_what_was_made() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    save_setups(root, &[setup("Rating scale", Some(BUILDER), json!([{ "kind": "click", "selector": { "css": "#save" } }]))]);
    let cancel = Arc::new(AtomicBool::new(false));
    let at = Arc::new(Mutex::new(None));
    let (stop, when, releases) = (cancel.clone(), at.clone(), Arc::new(AtomicUsize::new(0)));
    let mut d = app().with_capture(NetCapture::default()).answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && releases.fetch_add(1, Ordering::SeqCst) == 1 {
            stop.store(true, Ordering::SeqCst);
            *when.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
        }
        None
    });
    d.late_capture = Some((at, capture_with_save("/hr/scale/save", r#"{"data":{"Id":301}}"#)));
    let mut b = Fake::with(vec![d]);
    let patient = Timing { expect_ms: 2000, ..quick() };
    let r = ready_with(root, &mut b, &db(&[EMPTY]), &script(json!({})), None, MayBuild::Yes, &RunMemory::default(), &patient, &cancel).await;
    assert_eq!(blocked(&r), STOPPED);
    assert_eq!(listed(root), vec!["301"]);
    assert_eq!(b.closed.len(), 1);
}

/// A setup that begins with a guard: the Stop lands inside it, after the save
/// click it holds, so the guard's own outcome is the Stop and yet the record
/// may be there.
#[tokio::test]
async fn a_stop_inside_a_setups_first_guard_still_lists_what_was_made() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let guard = json!([{ "kind": "when_visible", "selector": { "css": "#save" }, "then": [
        { "kind": "click", "selector": { "css": "#save" } },
        { "kind": "click", "selector": { "css": "#save" } }
    ] }]);
    save_setups(root, &[setup("Rating scale", Some(BUILDER), guard)]);
    let cancel = Arc::new(AtomicBool::new(false));
    let at = Arc::new(Mutex::new(None));
    let (stop, when, releases) = (cancel.clone(), at.clone(), Arc::new(AtomicUsize::new(0)));
    let mut d = app().with_capture(NetCapture::default()).answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && releases.fetch_add(1, Ordering::SeqCst) == 1 {
            stop.store(true, Ordering::SeqCst);
            *when.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
        }
        None
    });
    d.late_capture = Some((at, capture_with_save("/hr/scale/save", r#"{"data":{"Id":302}}"#)));
    let mut b = Fake::with(vec![d]);
    let patient = Timing { expect_ms: 2000, ..quick() };
    let r = ready_with(root, &mut b, &db(&[EMPTY]), &script(json!({})), None, MayBuild::Yes, &RunMemory::default(), &patient, &cancel).await;
    assert_eq!(blocked(&r), STOPPED);
    assert_eq!(listed(root), vec!["302"]);
}

#[tokio::test]
async fn the_find_never_lists_a_record_the_build_did_not_make() {
    let _leases = crate::serial::account_leases();
    for found in [row("77", "AUTOTEST Somebody else's"), row("NULL", "AUTOTEST Rating")] {
        let dir = project();
        let root = dir.path();
        let mut b = Fake::with(vec![app()]);
        let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found]), &script(json!({})), &RunMemory::default()).await;
        // The steps still use it.
        assert_eq!(r.check.blocked, None);
        assert_eq!(r.check.built, vec!["Rating scale".to_string()]);
        assert_eq!(r.check.not_listed, vec!["Rating scale".to_string()], "{found}");
        assert!(r.records.get("Rating scale").is_some());
        assert!(listed(root).is_empty(), "{found}: {:?}", listed(root));
    }
    // The name is compared trimmed and in any case.
    let dir = project();
    let mut b = Fake::with(vec![app()]);
    let db = db(&[EMPTY, EMPTY, &row("12", "autotest RATING ")]);
    ready(dir.path(), &mut b, &db, &script(json!({})), &RunMemory::default()).await;
    assert_eq!(listed(dir.path()), vec!["12"]);
}

#[tokio::test]
async fn a_failed_build_asks_once_more_only_to_list_what_it_made() {
    let _leases = crate::serial::account_leases();
    let failing = json!([
        { "kind": "click", "selector": { "css": "#save" } },
        { "kind": "click", "selector": { "css": "#missing" } }
    ]);
    for (found, expect) in [(found_rows(), vec!["12"]), (row("77", "AUTOTEST Other"), vec![])] {
        let dir = project();
        let root = dir.path();
        save_setups(root, &[setup("Rating scale", Some(BUILDER), failing.clone())]);
        let mut b = Fake::with(vec![stateful_app(false, Some("#missing")).0]);
        let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found]), &script(json!({})), &RunMemory::default()).await;
        assert!(blocked(&r).contains("stopped at action 2 (click)"), "{}", blocked(&r));
        assert_eq!(blocked(&r).ends_with(SUFFIX), expect.is_empty(), "{}", blocked(&r));
        assert!(r.records.get("Rating scale").is_none() && r.check.built.is_empty());
        assert_eq!(listed(root), expect);
    }
}

#[tokio::test]
async fn a_capture_that_does_not_know_the_site_leaves_the_find_to_list() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let mut b = Fake::with(vec![app().with_capture(NetCapture::default())]);
    let r = ready(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(listed(dir.path()), vec!["12"]);
}

#[tokio::test]
async fn a_save_from_before_the_build_is_not_taken() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let cap = capture_dated("/hr/scale/save", r#"{"data":{"Id":301}}"#, -3600);
    let mut b = Fake::with(vec![app().with_capture(cap)]);
    ready(dir.path(), &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(listed(dir.path()), vec!["12"]);
}

#[tokio::test]
async fn a_record_that_turns_up_while_the_account_is_waited_for_is_used_not_built() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let mut b = Fake::none();
    let r = ready(dir.path(), &mut b, &db(&[EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(r.check.blocked, None);
    assert!(r.check.built.is_empty());
    assert_eq!(r.records.get("Rating scale").unwrap().id.as_deref(), Some("12"));
    assert_eq!(b.opened, 0);
}

#[tokio::test]
async fn a_busy_account_or_a_browser_that_does_not_open_is_not_the_runs_one_build() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let env = v2_lib::environments::active(root).unwrap().id;
    let memory = RunMemory::default();
    let s = script(json!({}));
    let mut b = Fake::none();

    let other = lease::try_acquire(&env, BUILDER, Holder::Case { run: RUN.into() }).unwrap();
    let r = ready(root, &mut b, &db(&[EMPTY]), &s, &memory).await;
    assert!(blocked(&r).starts_with("the record could not be built: "), "{}", blocked(&r));
    assert!(blocked(&r).contains("another case in this run"), "{}", blocked(&r));
    assert_eq!(b.opened, 0);
    drop(other);

    let r = ready(root, &mut b, &db(&[EMPTY]), &s, &memory).await;
    assert_eq!(blocked(&r), "the record could not be built: the browser did not open: Edge is not installed");

    b.queue.push_back(app());
    let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &s, &memory).await;
    assert_eq!(r.check.blocked, None);
    assert_eq!(r.check.built, vec!["Rating scale".to_string()]);
}

#[tokio::test]
async fn a_failed_sign_in_is_not_tried_again() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    let memory = RunMemory::default();
    let s = script(json!({}));
    let mut b = Fake::with(vec![stateful_app(false, Some("#user")).0, app()]);
    let r = ready(root, &mut b, &db(&[EMPTY]), &s, &memory).await;
    let said = blocked(&r).to_string();
    assert_eq!(said, "the record could not be built: setup \"Rating scale\" could not sign in as build-builder");
    assert!(!said.contains("://") && !said.contains(SUFFIX), "{said}");
    let r = ready(root, &mut b, &db(&[&found_rows()]), &s, &memory).await;
    assert_eq!(blocked(&r), said);
    assert_eq!(b.opened, 1);
}

#[tokio::test]
async fn a_case_that_needs_a_ruling_has_nothing_built_for_it() {
    use v2_lib::autorun::divergences::{report_in, update, DivergenceKind};
    let dir = project();
    let root = dir.path();
    update(root, ORG, PROJECT, |list| {
        report_in(list, 7, 1, "exactly 4 levels", "6 levels", DivergenceKind::Data, 1_700_000_000_000).map(|_| ())
    })
    .unwrap();
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert!(blocked(&r).starts_with("needs a ruling: step 1:"), "{}", blocked(&r));
    assert_eq!(b.opened, 0);
}

fn in_area(area: &str, actions: Value) -> Value {
    let mut v = setup("Rating scale", Some(BUILDER), actions);
    v["area"] = json!(area);
    v
}

fn record_the_leave_area(root: &Path) {
    let leave: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "area": "Leave",
        "clicks": [ { "role": "link", "name": "Leave", "exact": true } ],
        "arrived": "/hr/leave", "recorded": "2026-10-05T10:00:00Z"
    }))
    .unwrap();
    save_nav(root, ORG, PROJECT, &NavFile { direct_urls: false, modules: vec![leave], save_words: vec![], protected: vec![] })
        .unwrap();
    v2_lib::autorun::recipe::save_recipe(root, ORG, PROJECT, &common::menu_recipe()).unwrap();
}

#[tokio::test]
async fn a_setup_with_an_area_makes_the_trip_first_and_counts_its_own_actions() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    record_the_leave_area(root);
    let actions = json!([
        { "kind": "click", "selector": { "css": "#save" } },
        { "kind": "check_text", "value": "no" }
    ]);
    save_setups(root, &[in_area("Leave", actions)]);
    let (d, menu) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let mut b = Fake::with(vec![d]);
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert!(
        blocked(&r).starts_with("the record could not be built: setup \"Rating scale\" stopped at action 2 (check_text)"),
        "{}",
        blocked(&r)
    );
    let log = menu.log.lock().unwrap().clone();
    let at = |what: &str| log.iter().position(|l| l == what).unwrap_or_else(|| panic!("no {what} in {log:?}"));
    assert!(at("click Leave") < at("click #save"), "{log:?}");
}

#[tokio::test]
async fn a_setup_whose_area_is_gone_is_refused_before_anything_opens() {
    let dir = project();
    let root = dir.path();
    record_the_leave_area(root);
    save_setups(root, &[in_area("Payroll", actions())]);
    let mut b = Fake::none();
    let r = ready(root, &mut b, &db(&[EMPTY]), &script(json!({})), &RunMemory::default()).await;
    assert_eq!(
        blocked(&r),
        format!("the record could not be built: {}", v2_lib::autorun::nav::unrecorded_area("Payroll"))
    );
    assert_eq!(b.opened, 0);
}

/// A second create no save answered an id for is not on the Clean up list,
/// and the case says so.
#[tokio::test]
async fn another_create_with_no_captured_id_is_said_on_the_case() {
    let _leases = crate::serial::account_leases();
    for (creates, expect) in [(1, vec![]), (2, vec!["Rating scale".to_string()])] {
        let dir = project();
        let root = dir.path();
        let mut s = setup("Rating scale", Some(BUILDER), json!([{ "kind": "click", "selector": { "css": "#save" } }]));
        if creates == 2 {
            s["creates"].as_array_mut().unwrap().push(
                json!({ "kind": "band", "name": "AUTOTEST Band", "request": "POST /hr/band/save", "id_at": "/data/Id" }),
            );
        }
        save_setups(root, &[s]);
        let cap = capture_with_save("/hr/scale/save", r#"{"data":{"Id":301}}"#);
        let mut b = Fake::with(vec![app().with_capture(cap)]);
        let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
        assert_eq!(r.check.blocked, None);
        assert_eq!(r.check.not_listed, expect);
        assert_eq!(listed(root), vec!["301"]);
    }
}

/// A list that cannot be written is said on the case, built or failed.
#[tokio::test]
async fn a_list_that_cannot_be_written_is_said_on_the_case() {
    let _leases = crate::serial::account_leases();
    let failing = json!([
        { "kind": "click", "selector": { "css": "#save" } },
        { "kind": "click", "selector": { "css": "#missing" } }
    ]);
    for fails in [false, true] {
        let dir = project();
        let root = dir.path();
        if fails {
            save_setups(root, &[setup("Rating scale", Some(BUILDER), failing.clone())]);
        }
        // A folder where the list's file goes: it can be neither read nor written.
        std::fs::create_dir_all(test_made::path(root)).unwrap();
        let cap = capture_with_save("/hr/scale/save", r#"{"data":{"Id":301}}"#);
        let driver = if fails { stateful_app(false, Some("#missing")).0 } else { app() };
        let mut b = Fake::with(vec![driver.with_capture(cap)]);
        let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
        if fails {
            assert!(blocked(&r).ends_with(SUFFIX), "{}", blocked(&r));
            assert!(r.check.not_listed.is_empty());
        } else {
            assert_eq!(r.check.blocked, None);
            assert_eq!(r.check.not_listed, vec!["Rating scale".to_string()]);
        }
    }
}

/// The actions ran clean and only the second look got no answer: the case is
/// Blocked for that, and the next look decides.
#[tokio::test]
async fn a_second_look_with_no_answer_leaves_the_next_look_to_decide() {
    let _leases = crate::serial::account_leases();
    let silent = || Err("TCP Provider: No connection could be made".to_string());
    for there in [true, false] {
        let dir = project();
        let root = dir.path();
        let mut b = Fake::with(vec![app()]);
        let next = if there { found_rows() } else { EMPTY.to_string() };
        let db = db_of(vec![Ok(EMPTY.into()), Ok(EMPTY.into()), silent(), Ok(next)]);
        let memory = RunMemory::default();
        let r = ready(root, &mut b, &db, &script(json!({})), &memory).await;
        assert_eq!(blocked(&r), format!("{DID_NOT_ANSWER}{SUFFIX}"));
        assert_eq!(r.check.built, vec!["Rating scale".to_string()]);
        memory.network_back();
        let r = ready(root, &mut b, &db, &script(json!({})), &memory).await;
        if there {
            assert_eq!(r.check.blocked, None, "{:?}", r.check);
        } else {
            assert!(blocked(&r).contains("which this run built and which is no longer there"), "{}", blocked(&r));
        }
        assert_eq!(b.opened, 1);
    }
}

/// The project's recipe names two sides, and its "Leave" area records none.
fn sideless_area(root: &std::path::Path) {
    let mut recipe = serde_json::to_value(common::recipe()).unwrap();
    recipe["modes"] = json!([
        { "name": "Admin", "shown": { "css": "#offer-ss" }, "switch": { "css": "#offer-admin" } },
        { "name": "Self Service", "shown": { "css": "#offer-admin" }, "switch": { "css": "#offer-ss" } }
    ]);
    let recipe = serde_json::from_value(recipe).unwrap();
    v2_lib::autorun::recipe::save_recipe(root, ORG, PROJECT, &recipe).unwrap();
    let area = serde_json::from_value(json!({
        "area": "Leave", "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": "/", "start": "/",
        "recorded": "2026-10-21T10:00:00Z"
    }))
    .unwrap();
    v2_lib::autorun::nav::put_path(root, ORG, PROJECT, area).unwrap();
}

#[tokio::test]
async fn a_builds_trip_keeps_the_sentence_about_the_side_for_the_case() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    sideless_area(root);
    let mut with_area = setup("Rating scale", Some(BUILDER), actions());
    with_area["area"] = json!("Leave");
    save_setups(root, &[with_area]);
    let mut b = Fake::with(vec![app()]);
    let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    let notice = r.check.notice.unwrap_or_default();
    assert!(notice.contains("\"Leave\" was opened on the Admin side; the area has no side saved."), "{notice} {:?}", r.check.blocked);
}

#[tokio::test]
async fn a_setups_own_return_to_area_keeps_the_sentence_too() {
    let _leases = crate::serial::account_leases();
    let dir = project();
    let root = dir.path();
    sideless_area(root);
    let mut own = actions();
    own.as_array_mut().unwrap().insert(0, json!({ "kind": "return_to_area", "area": "Leave" }));
    save_setups(root, &[setup("Rating scale", Some(BUILDER), own)]);
    let mut b = Fake::with(vec![app()]);
    let r = ready(root, &mut b, &db(&[EMPTY, EMPTY, &found_rows()]), &script(json!({})), &RunMemory::default()).await;
    let notice = r.check.notice.unwrap_or_default();
    assert!(notice.contains("\"Leave\" was opened on the Admin side; the area has no side saved."), "{notice} {:?}", r.check.blocked);
}
