//! Auto Test scripts that opt in to performance cycle clean-up: the field,
//! the two placeholders, the save gate, and the runner's tag before the
//! steps and clean-up after them, against a fake browser and a mock seeder.

use crate::common::{self, FakePage, ScriptedDriver};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use v2_lib::autorun::db_check::DbSource;
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::replay::run_case_reusing_db;
use v2_lib::autorun::replay_to::{replay_to_checked, ReplayEnd, ReplayRequest, ReplayState};
use v2_lib::autorun::preconditions::PreconditionDb;
use v2_lib::autorun::{CaseRecord, CaseScript};
use v2_lib::browser::timing::Timing;
use v2_lib::db::{MemoryStore, SecretStore};
use v2_lib::environments::{seeder_key_target, Environment};
use v2_lib::modules::Module;
use v2_lib::commands::seeder::leftover_cycles;
use v2_lib::seeder::types::CycleSummary;
use v2_lib::seeder::case::{blocked, check_component_for, check_saved, CaseSeeder, CLEANS_UP, NOT_ON_THIS_MACHINE};
use v2_lib::seeder::session::SeederCx;
use v2_lib::seeder::trace::{load, trace_path, Owner};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const PREFIX: &str = "QA-AUTO ";
const ENV_ID: &str = "env-aaaaaaaa";
const CASE: i32 = 7;
const VALUE: &str = "{{seeder.cycle_prefix}}TCM X {{run.tag}}";

fn quick() -> Timing {
    Timing { action_ms: 300, expect_ms: 150, nav_ms: 300, poll_ms: 10, highlight_ms: 0, lease_wait_ms: 300 }
}

fn env_at(address: &str) -> Environment {
    serde_json::from_value(json!({
        "id": ENV_ID,
        "name": "Test",
        "start_url": "https://pms.example.test/",
        "db_id": "own",
        "test_environment": true,
        "seeder": { "pms_address": address },
    }))
    .unwrap()
}

fn store_with_key() -> Arc<MemoryStore> {
    let store = Arc::new(MemoryStore::default());
    store.put(&seeder_key_target(ENV_ID), "KEY").unwrap();
    store
}

fn cx(dir: &Path, server: &MockServer, slot: u16) -> SeederCx {
    SeederCx { slot, data_dir: dir.to_path_buf(), env: env_at(&server.uri()), store: store_with_key() }
}

fn seeder_for(dir: &Path, server: &MockServer, run: &str) -> CaseSeeder {
    CaseSeeder { cx: cx(dir, server, 0), owner: Owner::CaseRun { run: run.into(), case_id: CASE } }
}

fn json_body(v: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(v.to_string(), "application/json")
}

/// A seeder with one cycle that carries whatever tag the trace issued last,
/// named the way the script names it. Every real delete is noted as "delete <id>".
async fn seeder(dir: &Path, log: Arc<Mutex<Vec<String>>>, health: u16, list: u16) -> MockServer {
    let server = MockServer::start().await;
    let health_answer = if health == 200 {
        json_body(json!({ "status": "ok", "version": "1", "namePrefix": PREFIX }))
    } else {
        ResponseTemplate::new(health)
    };
    Mock::given(method("GET")).and(path("/health")).respond_with(health_answer).mount(&server).await;
    let data = dir.to_path_buf();
    Mock::given(method("GET"))
        .and(path("/cycles"))
        .respond_with(move |_: &Request| {
            if list != 200 {
                return ResponseTemplate::new(list);
            }
            let trace = load(&trace_path(&data, ENV_ID));
            let cycles: Vec<Value> = trace
                .tags
                .iter()
                .map(|t| json!({ "id": 40, "name": format!("{PREFIX}TCM X {}", t.tag), "status": "Open" }))
                .take(1)
                .collect();
            json_body(json!({ "cycles": cycles }))
        })
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path_regex(r"^/cycles/\d+/delete$"))
        .respond_with(move |req: &Request| {
            let id: i64 = req.url.path().split('/').nth(2).unwrap().parse().unwrap();
            log.lock().unwrap().push(format!("delete {id}"));
            json_body(json!({ "cycleId": id, "name": "gone", "status": "Open", "dryRun": false, "totalRows": 7, "deleted": [], "detached": [] }))
        })
        .mount(&server)
        .await;
    server
}

fn script(extra: Value) -> CaseScript {
    let mut base = json!({
        "case_id": CASE,
        "title": "Cycle case",
        "steps": [
            { "step_number": 1, "actions": [ { "kind": "fill", "selector": { "css": "#name" }, "value": VALUE } ] },
            { "step_number": 2, "actions": [ { "kind": "check_text", "value": "Saved" } ] }
        ],
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        base[k] = v;
    }
    serde_json::from_value(base).unwrap()
}

fn opted_in() -> CaseScript {
    script(json!({ "cleanup": ["pms_cycles"] }))
}

fn browser(body_has_text: bool) -> ScriptedDriver {
    let page = FakePage { body_has_text, ..FakePage::default() };
    ScriptedDriver::new(move |m, p| {
        if m == "Network.getCookies" {
            return Ok(json!({ "cookies": [ { "name": "sid", "value": "abc" } ] }));
        }
        page.answer(m, p)
    })
}

async fn run(
    d: &mut ScriptedDriver,
    root: &Path,
    script: &CaseScript,
    seeder: Option<&CaseSeeder>,
    cancel: &AtomicBool,
    mut on_step: impl FnMut(i32) + Send,
) -> CaseRecord {
    let mut lease = Held::new(Holder::Case { run: "run-1".into() }, Duration::from_millis(300));
    run_case_reusing_db(
        d, root, "acme", "Web", &mut lease, script, None, None, &quick(), cancel, false, None, &DbSource::default(), seeder, &mut on_step,
    )
    .await
}

fn typed(d: &ScriptedDriver) -> Vec<String> {
    d.calls_to("Input.insertText").iter().map(|c| c["text"].as_str().unwrap_or("").to_string()).collect()
}

fn deletes(log: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    log.lock().unwrap().iter().filter(|l| l.starts_with("delete")).cloned().collect()
}

fn lines(rec: &CaseRecord) -> Vec<String> {
    rec.cleanup.iter().flat_map(|s| s.outcomes.iter().map(|o| o.detail.clone())).collect()
}

#[test]
fn plain_script_serialises_exactly_as_before() {
    let text = r#"{"case_id":1,"title":"Plain","steps":[{"step_number":1,"actions":[{"kind":"check_text","value":"ok"}]}]}"#;
    let s: CaseScript = serde_json::from_str(text).unwrap();
    assert!(s.cleanup.is_empty());
    assert_eq!(serde_json::to_string(&s).unwrap(), text);
    let v: Value = serde_json::to_value(&s).unwrap();
    assert!(v.get("cleanup").is_none(), "{v}");

    let with = script(json!({ "cleanup": ["pms_cycles"] }));
    assert_eq!(serde_json::to_value(&with).unwrap()["cleanup"], json!(["pms_cycles"]));
}

#[tokio::test]
async fn plain_script_makes_no_seeder_call() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    let plain = script(json!({}));
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &plain, Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Passed", "{rec:?}");
    assert!(server.received_requests().await.unwrap().is_empty());
    assert!(rec.cleanup.is_none());
    assert!(!trace_path(dir.path(), ENV_ID).exists());
}

#[tokio::test]
async fn opted_in_case_fills_tag_and_prefix_and_cleans_up_after_pass() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;

    let trace = load(&trace_path(dir.path(), ENV_ID));
    assert_eq!(trace.tags.len(), 1);
    let tag = &trace.tags[0].tag;
    assert_eq!(trace.tags[0].owner, Owner::CaseRun { run: "run-1".into(), case_id: CASE });
    assert_eq!(typed(&d), vec![format!("{PREFIX}TCM X {tag}")]);
    assert_eq!(rec.proposed, "Passed", "{rec:?}");
    assert_eq!(deletes(&log), vec!["delete 40"]);
    assert!(trace.tags[0].closed_ms.is_some());
    assert_eq!(lines(&rec), vec!["Deleted cycle gone (7 rows)".to_string()]);
    assert!(rec.cleanup_line().is_none(), "a clean-up journal line is never a failure");
}

#[tokio::test]
async fn cleans_up_after_failed_and_cancelled_cases() {
    let _on = crate::serial::crystal_on();
    // Failed: the check finds no text.
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    let mut d = browser(false);
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Failed", "{rec:?}");
    assert_eq!(deletes(&log), vec!["delete 40"]);

    // Cancelled: the stop lands while step 1 runs, so step 2 never starts.
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    let mut d = browser(true);
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &cancel, move |n| {
        if n == 1 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .await;
    assert_eq!(rec.proposed, "", "{rec:?}");
    assert_eq!(deletes(&log), vec!["delete 40"], "a stopped case is still cleaned up");
}

#[tokio::test]
async fn cancelled_before_sign_in_issues_no_tag_and_calls_nothing() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(true), |_| {}).await;
    assert_eq!(rec.proposed, "");
    assert!(server.received_requests().await.unwrap().is_empty());
    assert!(load(&trace_path(dir.path(), ENV_ID)).tags.is_empty());
    assert!(typed(&d).is_empty());
}

#[tokio::test]
async fn seeder_off_blocks_before_any_step() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 404, 200).await;
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Blocked", "{rec:?}");
    assert!(rec.reason.starts_with(CLEANS_UP), "{}", rec.reason);
    assert!(rec.reason.ends_with(", and the PMS seeder is not switched on for this site."), "{}", rec.reason);
    assert!(typed(&d).is_empty(), "no step ran");
    assert!(deletes(&log).is_empty());
}

#[tokio::test]
async fn a_case_with_no_seeder_to_use_is_blocked_with_the_module_sentence() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), None, &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Blocked", "{rec:?}");
    assert!(rec.reason.starts_with(CLEANS_UP), "{}", rec.reason);
    assert!(typed(&d).is_empty());
    // Locked: the one sentence that names no module.
    assert_eq!(NOT_ON_THIS_MACHINE, "This case needs a module that is not available on this machine.");
}

#[tokio::test]
async fn cleanup_failure_keeps_the_verdict() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 500).await;
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Passed", "{rec:?}");
    assert!(lines(&rec).iter().any(|l| l.starts_with("Could not delete")), "{:?}", lines(&rec));
    assert!(rec.cleanup_line().is_none());
    let trace = load(&trace_path(dir.path(), ENV_ID));
    assert!(trace.open_tags().is_empty(), "the case is over, so its tag is closed");
    assert_eq!(trace.leftovers.len(), 1);
    // Closed, so the Leftovers panel can list the cycle and delete it.
    let live = [CycleSummary { id: 40, name: format!("{PREFIX}TCM X {}", trace.tags[0].tag), status: "Open".into() }];
    assert_eq!(leftover_cycles(&live, PREFIX, &trace, u64::MAX).len(), 1);
}

#[tokio::test]
async fn a_clean_up_that_cannot_start_closes_the_tag_too() {
    use std::sync::atomic::AtomicUsize;
    use v2_lib::browser::cdp::CdpError;
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    // The cookies are readable for the tag and gone by the clean-up.
    let reads = Arc::new(AtomicUsize::new(0));
    let page = FakePage { body_has_text: true, ..FakePage::default() };
    let mut d = ScriptedDriver::new(move |m, p| {
        if m == "Network.getCookies" {
            if reads.fetch_add(1, Ordering::SeqCst) == 0 {
                return Ok(json!({ "cookies": [ { "name": "sid", "value": "abc" } ] }));
            }
            return Err(CdpError::Protocol { method: m.to_string(), message: "no".into() });
        }
        page.answer(m, p)
    });
    let rec = run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, "run-1")), &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Passed", "{rec:?}");
    assert!(deletes(&log).is_empty());
    let trace = load(&trace_path(dir.path(), ENV_ID));
    assert!(trace.open_tags().is_empty(), "closed, so it can be found and deleted");
    assert_eq!(trace.leftovers.len(), 1);
}

#[tokio::test]
async fn two_runs_get_different_tags() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    for run_id in ["run-1", "run-2"] {
        let mut d = browser(true);
        run(&mut d, dir.path(), &opted_in(), Some(&seeder_for(dir.path(), &server, run_id)), &AtomicBool::new(false), |_| {}).await;
    }
    let trace = load(&trace_path(dir.path(), ENV_ID));
    assert_eq!(trace.tags.len(), 2);
    assert_ne!(trace.tags[0].tag, trace.tags[1].tag);
}

fn project(root: &Path, script: &CaseScript) {
    use v2_lib::autorun::accounts::save_accounts;
    use v2_lib::autorun::nav::{save_nav, ModulePath, NavFile};
    use v2_lib::autorun::recipe::save_recipe;
    let area: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "area": "Leave",
        "clicks": [ { "role": "link", "name": "Leave", "exact": true } ],
        "arrived": "/hr/leave", "recorded": "2026-10-05T10:00:00Z"
    }))
    .unwrap();
    save_nav(root, "acme", "Web", &NavFile { direct_urls: false, modules: vec![area], save_words: vec![], protected: vec![] }).unwrap();
    save_recipe(root, "acme", "Web", &common::menu_recipe()).unwrap();
    save_accounts(root, &[common::account()]).unwrap();
    v2_lib::autorun::store::save_script(root, script).unwrap();
}

fn replaying(steps: Value) -> CaseScript {
    serde_json::from_value(json!({
        "case_id": CASE, "title": "Replayed", "account": "admin", "area": "Leave", "cleanup": ["pms_cycles"], "steps": steps
    }))
    .unwrap()
}

fn three_clicks() -> Value {
    json!([
        { "step_number": 1, "actions": [ { "kind": "click", "selector": { "css": "#s1-{{run.tag}}" } } ] },
        { "step_number": 2, "actions": [ { "kind": "click", "selector": { "css": "#s2" } } ] },
        { "step_number": 3, "actions": [ { "kind": "click", "selector": { "css": "#s3" } } ] }
    ])
}

async fn replay(root: &Path, server: &MockServer, step: i32, slot: u16) -> (ReplayEnd, common::MenuApp) {
    let (mut d, app) = common::menu_app(&[("link", "Leave", "/hr/leave")], "/hr/home/index", 0);
    let state = ReplayState::new();
    state.set_seeder(Some(cx(root, server, slot)));
    let mut account = None;
    let mut guarded = None;
    let mut held = Held::supervised();
    let end = replay_to_checked(
        &mut d,
        &mut v2_lib::autorun::setup::NoBrowsers::<ScriptedDriver>::default(),
        root,
        "acme",
        "Web",
        &ReplayRequest { case_id: CASE, step, db_read_access: false },
        &mut account,
        &mut held,
        &mut guarded,
        true,
        &quick(),
        &state,
        || -> PreconditionDb<common::FakeStageDb> { PreconditionDb::ReadingOff },
        |_, _| {},
    )
    .await;
    (end, app)
}

#[tokio::test]
async fn stop_at_step_replay_leaves_cleanup_to_the_slot() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    project(dir.path(), &replaying(three_clicks()));
    let (end, app) = replay(dir.path(), &server, 3, 2).await;
    assert!(matches!(end, ReplayEnd::Ready { .. }), "{end:?}");
    assert!(deletes(&log).is_empty(), "the browser is still open: nothing is deleted yet");
    let trace = load(&trace_path(dir.path(), ENV_ID));
    let open = trace.open_tags();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].owner, Owner::Session { slot: 2 });
    let clicked = app.log.lock().unwrap().clone();
    assert!(clicked.contains(&format!("click #s1-{}", open[0].tag)), "{clicked:?}");
}

#[tokio::test]
async fn a_replay_to_the_end_cleans_up_like_a_case() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log.clone(), 200, 200).await;
    project(dir.path(), &replaying(three_clicks()));
    let (end, _) = replay(dir.path(), &server, 4, 2).await;
    assert!(matches!(end, ReplayEnd::Ready { whole: Some(3), .. }), "{end:?}");
    assert_eq!(deletes(&log), vec!["delete 40"]);
    assert!(load(&trace_path(dir.path(), ENV_ID)).open_tags().is_empty());
}

#[test]
fn save_gate_refusals() {
    let with_tag = opted_in();
    assert_eq!(check_saved(&with_tag, true, true), Ok(()));
    assert_eq!(check_saved(&script(json!({})), true, true).unwrap_err(), "{{run.tag}} and {{seeder.cycle_prefix}} work only in a script with cleanup pms_cycles.");

    let no_tag: CaseScript = serde_json::from_value(json!({
        "case_id": CASE, "title": "t", "cleanup": ["pms_cycles"],
        "steps": [ { "step_number": 1, "actions": [ { "kind": "check_text", "value": "x" } ] } ]
    }))
    .unwrap();
    assert_eq!(check_saved(&no_tag, true, true).unwrap_err(), "A script with cleanup pms_cycles must use {{run.tag}} in the cycle's name.");

    // Only the prefix is not enough.
    let prefix_only: CaseScript = serde_json::from_value(json!({
        "case_id": CASE, "title": "t", "cleanup": ["pms_cycles"],
        "steps": [ { "step_number": 1, "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": "{{seeder.cycle_prefix}}x" } ] } ]
    }))
    .unwrap();
    assert!(check_saved(&prefix_only, true, true).is_err());

    // Module off: the module's own sentence - the one that names nothing while locked.
    assert_eq!(check_saved(&with_tag, false, true).unwrap_err(), Module::Seeder.off_sentence_for(true));
    assert_eq!(check_saved(&with_tag, false, false).unwrap_err(), v2_lib::modules::NOT_AVAILABLE);
    // A plain script saves whatever the module says.
    let plain: CaseScript = serde_json::from_str(r#"{"case_id":1,"title":"P","steps":[{"step_number":1,"actions":[{"kind":"check_text","value":"ok"}]}]}"#).unwrap();
    assert_eq!(check_saved(&plain, false, false), Ok(()));
    // Placeholders inside a component's inputs count as written in the script.
    let via_component: CaseScript = serde_json::from_value(json!({
        "case_id": CASE, "title": "t", "cleanup": ["pms_cycles"],
        "steps": [ { "step_number": 1, "actions": [ { "kind": "use_component", "component": "Make", "inputs": { "name": "{{seeder.cycle_prefix}}A {{run.tag}}" } } ] } ]
    }))
    .unwrap();
    assert_eq!(check_saved(&via_component, true, true), Ok(()));
}

#[test]
fn components_refuse_cleanup() {
    let fine = json!({ "name": "Make", "description": "d", "inputs": [], "actions": [ { "kind": "check_text", "value": "ok" } ] });
    assert_eq!(check_component_for(&fine, true, true), Ok(()));
    let mut with_field = fine.clone();
    with_field["cleanup"] = json!(["pms_cycles"]);
    assert!(check_component_for(&with_field, true, true).unwrap_err().contains("component"));
    let with_tag = json!({ "name": "Make", "description": "d", "inputs": [], "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": "A {{run.tag}}" } ] });
    assert!(check_component_for(&with_tag, true, true).unwrap_err().contains("{{run.tag}}"));
}

#[test]
fn a_component_save_names_nothing_while_the_module_is_off() {
    let with_field = json!({ "name": "Make", "description": "d", "inputs": [], "cleanup": ["pms_cycles"], "actions": [] });
    let with_tag = json!({ "name": "Make", "description": "d", "inputs": [], "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": "A {{run.tag}}" } ] });
    let field = check_component_for(&with_field, false, false).unwrap_err();
    assert_eq!(field, "unknown field `cleanup`");
    assert_eq!(check_component_for(&with_tag, false, false), Err(v2_lib::modules::NOT_AVAILABLE.to_string()));
    for text in [field, v2_lib::modules::NOT_AVAILABLE.to_string()] {
        let low = text.to_lowercase();
        assert!(!low.contains("cycle") && !low.contains("seeder"), "{text}");
    }
    assert!(check_component_for(&with_field, true, true).unwrap_err().contains("component"));
}

#[test]
fn the_blocked_sentence_keeps_the_module_name_capital() {
    assert!(blocked("Seeder is switched off in Modules").ends_with(", and Seeder is switched off in Modules"));
    assert!(blocked("The PMS seeder is not switched on for this site.").ends_with(", and the PMS seeder is not switched on for this site."));
    assert!(blocked("no environment is selected yet.").ends_with(", and no environment is selected yet."));
}

fn saved_in(root: &Path) -> CaseScript {
    v2_lib::autorun::store::load_script(root, CASE).unwrap().unwrap()
}

fn nav_for(root: &Path) {
    use v2_lib::autorun::nav::{save_nav, NavFile};
    save_nav(root, "acme", "Web", &NavFile { direct_urls: true, modules: vec![], save_words: vec![], protected: vec![] }).unwrap();
}

#[test]
fn the_editor_can_remove_the_opt_in_and_never_add_it() {
    use v2_lib::commands::autorun::save_script_from_editor;
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    nav_for(dir.path());
    let plain_steps = json!([{ "step_number": 1, "actions": [ { "kind": "check_text", "value": "ok" } ] }]);
    let stored: CaseScript = serde_json::from_value(json!({ "case_id": CASE, "title": "t", "cleanup": ["pms_cycles"], "steps": [
        { "step_number": 1, "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": "{{seeder.cycle_prefix}}x {{run.tag}}" } ] } ] })).unwrap();
    v2_lib::autorun::store::save_script(dir.path(), &stored).unwrap();

    // Saved as the editor has it: the opt-in stays.
    save_script_from_editor(dir.path(), "acme", "Web", stored.clone()).unwrap();
    assert_eq!(saved_in(dir.path()).cleanup.len(), 1);

    // Removed with the steps still using the tag: refused, and the file is as it was.
    let mut removed = stored.clone();
    removed.cleanup = vec![];
    let why = save_script_from_editor(dir.path(), "acme", "Web", removed).unwrap_err();
    assert!(why.contains("work only in a script with cleanup pms_cycles"), "{why}");
    assert_eq!(saved_in(dir.path()).cleanup.len(), 1);

    // Removed along with the steps that used it: saved without it.
    let mut gone: CaseScript = serde_json::from_value(json!({ "case_id": CASE, "title": "t", "steps": plain_steps })).unwrap();
    gone.cleanup = vec![];
    save_script_from_editor(dir.path(), "acme", "Web", gone).unwrap();
    let after = saved_in(dir.path());
    assert!(after.cleanup.is_empty());
    assert!(serde_json::to_value(&after).unwrap().get("cleanup").is_none());

    // The editor cannot add it to a script that has none.
    let mut added = after.clone();
    added.cleanup = vec![v2_lib::autorun::CleanupKind::PmsCycles];
    let err = save_script_from_editor(dir.path(), "acme", "Web", added);
    // No tag in its steps: it would have been refused had it kept the opt-in; it saves as plain.
    assert!(err.is_ok(), "{err:?}");
    assert!(saved_in(dir.path()).cleanup.is_empty());
}

#[test]
fn every_save_path_applies_the_gate() {
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    nav_for(dir.path());
    let bad: CaseScript = serde_json::from_value(json!({ "case_id": CASE, "title": "t", "steps": [
        { "step_number": 1, "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": "x {{run.tag}}" } ] } ] })).unwrap();
    let why = v2_lib::autorun::nav::check_project_rules(dir.path(), "acme", "Web", &[bad]).unwrap_err();
    assert_eq!(why, format!("case {CASE}: {}", v2_lib::seeder::case::PLACEHOLDERS_NEED_OPT_IN));
    check_project_rules_ok(dir.path(), &opted_in());
}

fn check_project_rules_ok(root: &Path, s: &CaseScript) {
    v2_lib::autorun::nav::check_project_rules(root, "acme", "Web", std::slice::from_ref(s)).unwrap();
}

#[test]
fn a_saved_script_may_carry_cleanup_and_a_wrong_kind_is_refused() {
    let ok: Vec<CaseScript> = serde_json::from_value(json!([
        { "case_id": CASE, "title": "t", "cleanup": ["pms_cycles"], "steps": [ { "step_number": 1, "actions": [ { "kind": "check_text", "value": "x" } ] } ] }
    ]))
    .unwrap();
    assert_eq!(ok[0].cleanup.len(), 1);
    let bad = serde_json::from_value::<Vec<CaseScript>>(json!([{ "case_id": CASE, "title": "t", "cleanup": ["everything"], "steps": [] }]));
    assert!(bad.is_err());
}

#[test]
fn the_tool_list_names_cleanup_only_while_the_module_is_offered() {
    use std::collections::BTreeSet;
    let note = |on: BTreeSet<Module>, unlocked: bool| {
        let saved = Some((on, unlocked));
        let call = move |_m: &str, _p: &str, _b: &str| v2_lib::mcp::tools_reply_or_saved(Err("down".into()), saved.clone());
        let list = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
        list.contains("pms_cycles")
    };
    assert!(note(Module::ALL.into_iter().collect(), true));
    let mut locked: BTreeSet<Module> = Module::ALL.into_iter().collect();
    locked.remove(&Module::Seeder);
    assert!(!note(locked, false));
}

fn supervised_step() -> v2_lib::autorun::StepScript {
    serde_json::from_value(json!({
        "step_number": 1, "actions": [ { "kind": "fill", "selector": { "css": "#a" }, "value": VALUE } ]
    }))
    .unwrap()
}

/// A trace on disk with one open tag owned by `owner`.
fn trace_with_tag(dir: &Path, owner: Owner) -> String {
    use v2_lib::seeder::trace::{save, Trace};
    let mut trace = Trace::default();
    let tag = trace.issue(owner, 1);
    save(&trace_path(dir, ENV_ID), &trace).unwrap();
    tag
}

#[test]
fn a_supervised_step_takes_the_tag_its_replay_issued() {
    use v2_lib::seeder::case::{fill_step, forget, remember, NO_TAG_YET};
    let dir = tempfile::tempdir().unwrap();
    let tag = trace_with_tag(dir.path(), Owner::Session { slot: 3 });
    let plain: v2_lib::autorun::StepScript =
        serde_json::from_value(json!({ "step_number": 2, "actions": [ { "kind": "check_text", "value": "ok" } ] })).unwrap();
    let id = 91_001;
    forget(3, id);
    assert_eq!(fill_step(3, id, &supervised_step()), Err(NO_TAG_YET.to_string()));
    assert_eq!(fill_step(3, id, &plain).unwrap(), plain, "a step with no placeholder needs no tag");
    remember(3, id, dir.path(), ENV_ID, &tag, PREFIX);
    let filled = fill_step(3, id, &supervised_step()).unwrap();
    assert!(serde_json::to_string(&filled).unwrap().contains(&format!("QA-AUTO TCM X {tag}")), "{filled:?}");
    // Another slot's replay of the same case never lent this slot its tag.
    assert_eq!(fill_step(4, id, &supervised_step()), Err(NO_TAG_YET.to_string()));
    forget(3, id);
    assert_eq!(fill_step(3, id, &supervised_step()), Err(NO_TAG_YET.to_string()));
}

#[test]
fn a_tag_that_has_been_closed_is_never_used_again() {
    use v2_lib::seeder::case::{fill_step, remember, NO_TAG_YET};
    use v2_lib::seeder::trace::{load, save};
    let dir = tempfile::tempdir().unwrap();
    let tag = trace_with_tag(dir.path(), Owner::Session { slot: 3 });
    let id = 91_002;
    remember(3, id, dir.path(), ENV_ID, &tag, PREFIX);
    assert!(fill_step(3, id, &supervised_step()).is_ok());
    let file = trace_path(dir.path(), ENV_ID);
    let mut trace = load(&file);
    trace.close(&tag, 5);
    save(&file, &trace).unwrap();
    assert_eq!(fill_step(3, id, &supervised_step()), Err(NO_TAG_YET.to_string()));
}

#[tokio::test]
async fn a_slot_clean_up_forgets_what_its_replays_kept() {
    use v2_lib::seeder::case::{fill_step, remember, NO_TAG_YET};
    use v2_lib::seeder::session::clean_up_slot;
    let _on = crate::serial::crystal_on();
    let dir = tempfile::tempdir().unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(dir.path(), log, 200, 200).await;
    // The tag is open and owned by a case run, so the slot has nothing of its own to delete.
    let tag = trace_with_tag(dir.path(), Owner::CaseRun { run: "r".into(), case_id: 1 });
    let id = 91_003;
    remember(3, id, dir.path(), ENV_ID, &tag, PREFIX);
    assert!(fill_step(3, id, &supervised_step()).is_ok());
    let mut d = browser(true);
    clean_up_slot(&mut d, dir.path(), &env_at(&server.uri()), &*store_with_key(), 3).await;
    assert_eq!(fill_step(3, id, &supervised_step()), Err(NO_TAG_YET.to_string()));
}

#[tokio::test]
async fn a_locked_machine_blocks_an_opted_in_case_with_the_one_sentence() {
    let _guard = crate::serial::extras();
    v2_lib::extras::set_unlocked_in_memory(false);
    let dir = tempfile::tempdir().unwrap();
    let mut d = browser(true);
    let rec = run(&mut d, dir.path(), &opted_in(), None, &AtomicBool::new(false), |_| {}).await;
    assert_eq!(rec.proposed, "Blocked", "{rec:?}");
    assert_eq!(rec.reason, NOT_ON_THIS_MACHINE);
    assert!(typed(&d).is_empty());
    let all: Vec<String> = rec.steps.iter().flat_map(|s| s.outcomes.iter().map(|o| o.detail.clone())).collect();
    assert!(all.len() >= 3, "{all:?}");
    for detail in &all {
        let low = detail.to_lowercase();
        assert!(!low.contains("cycle") && !low.contains("seeder") && !low.contains("clean"), "{detail}");
    }
}

#[test]
fn the_cleanup_note_stays_while_only_one_tool_is_disabled() {
    use v2_lib::mcp::cleanup_note_offered;
    let all: Vec<String> = ["get_cycle_cleanup", "list_cleanup_cycles", "delete_cleanup_cycle"].map(String::from).to_vec();
    assert!(!cleanup_note_offered(&all), "module off: every seeder tool is disabled");
    assert!(cleanup_note_offered(&all[..1]), "one tool a person disabled leaves the note");
    assert!(cleanup_note_offered(&[]));
}

#[test]
fn a_locked_machine_hides_cleanup_from_the_script_an_assistant_reads() {
    use v2_lib::ai_bridge::autorun_script_read_at;
    let _guard = crate::serial::extras();
    v2_lib::extras::set_unlocked_in_memory(false);
    let dir = tempfile::tempdir().unwrap();
    v2_lib::autorun::store::save_script(dir.path(), &opted_in()).unwrap();
    let (code, body) = autorun_script_read_at(dir.path(), &format!("/autorun-script?case_id={CASE}"));
    assert_eq!(code, 200, "{body}");
    assert!(!body.contains("pms_cycles") && !body.contains("\"cleanup\""), "{body}");
}
