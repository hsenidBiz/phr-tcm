//! The seeder's assistant tools, the session wiring behind them and the
//! clean-up that runs when a discovery ends, against a fake browser and a
//! mock seeder.

use crate::autorun_discovery::{opened_for_discovery, TempDir};
use crate::common::ScriptedDriver;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use v2_lib::ai_bridge::{
    close_browser_in, delete_cleanup_cycle_in, end_discovery_as, get_cycle_cleanup_in, list_cleanup_cycles_in, DiscoveryBrowser,
    DiscoveryParts, EndedBy,
};
use v2_lib::ai_tools::{effective_disabled_for, module_of_tool, SEEDER_TOOLS};
use v2_lib::autorun::lease::Held;
use v2_lib::commands::autorun::{DiscoveryState, GuardOwner};
use v2_lib::db::{MemoryStore, SecretStore};
use v2_lib::environments::{seeder_key_target, Environment};
use v2_lib::modules::{Module, NOT_AVAILABLE};
use v2_lib::seeder::session::{clean_up_slot, delete_and_record, ready, site_cookie_header, SeederCx};
use v2_lib::seeder::trace::{load, save, trace_path, IssuedTag, Leftover, Owner, Trace};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOOLS: [&str; 3] = ["get_cycle_cleanup", "list_cleanup_cycles", "delete_cleanup_cycle"];
const PREFIX: &str = "QA-AUTO ";
const ENV_ID: &str = "env-aaaaaaaa";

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

fn cx(dir: &TempDir, server: &MockServer, slot: u16) -> SeederCx {
    SeederCx { slot, data_dir: dir.path().to_path_buf(), env: env_at(&server.uri()), store: store_with_key() }
}

fn json_body(v: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(v.to_string(), "application/json")
}

fn report(id: i64, name: &str, dry: bool) -> Value {
    json!({ "cycleId": id, "name": name, "status": "Open", "dryRun": dry, "totalRows": 7, "deleted": [], "detached": [] })
}

/// A seeder with `cycles`; every delete POST is noted in `log` as "delete <id>".
async fn seeder(cycles: &[(i64, &str)], log: Arc<Mutex<Vec<String>>>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(json_body(json!({ "status": "ok", "version": "1", "namePrefix": PREFIX })))
        .mount(&server)
        .await;
    let list: Vec<Value> = cycles.iter().map(|(id, n)| json!({ "id": id, "name": n, "status": "Open" })).collect();
    Mock::given(method("GET"))
        .and(path("/cycles"))
        .respond_with(json_body(json!({ "cycles": list })))
        .mount(&server)
        .await;
    let names: Vec<(i64, String)> = cycles.iter().map(|(i, n)| (*i, n.to_string())).collect();
    Mock::given(method("POST"))
        .and(path_regex(r"^/cycles/\d+/delete$"))
        .respond_with(move |req: &Request| {
            let id: i64 = req.url.path().split('/').nth(2).unwrap().parse().unwrap();
            let dry = req.url.query().is_some_and(|q| q.contains("dryRun=true"));
            if !dry {
                log.lock().unwrap().push(format!("delete {id}"));
            }
            let name = names.iter().find(|(i, _)| *i == id).map(|(_, n)| n.clone()).unwrap_or_default();
            json_body(report(id, &name, dry))
        })
        .mount(&server)
        .await;
    server
}

struct Fake {
    d: ScriptedDriver,
    lease: Held,
    account: Option<String>,
    discovery: Option<DiscoveryState>,
    guarded_case: Option<i32>,
    guard_owner: Option<GuardOwner>,
    log: Arc<Mutex<Vec<String>>>,
    cx: Option<SeederCx>,
}

impl DiscoveryBrowser for Fake {
    type D = ScriptedDriver;
    fn parts(&mut self) -> DiscoveryParts<'_, ScriptedDriver> {
        DiscoveryParts {
            driver: &mut self.d,
            lease: &mut self.lease,
            signed_in: &mut self.account,
            discovery: &mut self.discovery,
            guarded_case: &mut self.guarded_case,
            guard_owner: &mut self.guard_owner,
            overrides: None,
        }
    }
    fn close(self) {
        self.log.lock().unwrap().push("closed".into());
    }
    fn seeder_cx(&mut self) -> Option<SeederCx> {
        self.cx.clone()
    }
    fn opened_by_assistant(&mut self) -> bool {
        true
    }
}

fn browser(log: &Arc<Mutex<Vec<String>>>, cx: Option<SeederCx>, discovering: bool) -> Option<Fake> {
    let noted = log.clone();
    let d = ScriptedDriver::new(move |m, _p| {
        if m == "Network.getCookies" {
            noted.lock().unwrap().push("cookies read".into());
            return Ok(json!({ "cookies": [ { "name": "sid", "value": "abc" }, { "name": "theme", "value": "dark" } ] }));
        }
        Ok(json!({}))
    });
    Some(Fake {
        d,
        lease: Held::supervised(),
        account: None,
        discovery: if discovering { opened_for_discovery() } else { None },
        guarded_case: None,
        guard_owner: None,
        log: log.clone(),
        cx,
    })
}

fn open_tag(trace: &mut Trace, slot: u16) -> String {
    trace.issue(Owner::Session { slot }, 1)
}

fn said(a: &(u16, String)) -> Value {
    serde_json::from_str(&a.1).unwrap_or_else(|_| panic!("not JSON: {a:?}"))
}

fn trace_in(dir: &TempDir) -> Trace {
    load(&trace_path(dir.path(), ENV_ID))
}

#[test]
fn seeder_tools_belong_to_the_module() {
    assert_eq!(SEEDER_TOOLS, TOOLS);
    for t in TOOLS {
        assert_eq!(module_of_tool(t), Some(Module::Seeder), "{t}");
    }
}

#[test]
fn the_seeder_routes_belong_to_the_module_and_read_as_no_write() {
    use v2_lib::ai_bridge::{module_of_route, smells_like_a_write};
    for p in ["/seeder-cleanup", "/seeder-cycles", "/seeder-cycle-drop", "/seeder-guide"] {
        assert_eq!(module_of_route(p), Some(Module::Seeder), "{p}");
        assert!(!smells_like_a_write("POST", p), "{p}");
        assert!(!smells_like_a_write("GET", p), "{p}");
    }
}

fn locked_set() -> BTreeSet<Module> {
    v2_lib::modules::effective(&Module::ALL.into_iter().collect(), false)
}

#[test]
fn locked_machine_lists_none_and_refusal_names_nothing() {
    let on = locked_set();
    assert!(!on.contains(&Module::Seeder));
    let off = effective_disabled_for(&[], &on);
    for t in TOOLS {
        assert!(off.iter().any(|o| o == t), "{t}");
        assert_eq!(
            v2_lib::mcp::refusal_text_for(t, &on, false),
            format!("The `{t}` tool is not available: {}.", NOT_AVAILABLE.trim_end_matches('.'))
        );
    }
    let saved = Some((on, false));
    let call = move |_m: &str, _p: &str, _b: &str| v2_lib::mcp::tools_reply_or_saved(Err("down".into()), saved.clone());
    let list = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
    for t in TOOLS {
        assert!(!list.contains(t), "{t} listed on a locked machine");
    }
    assert!(!list.to_lowercase().contains("seeder"), "the locked list names the module");
}

#[test]
fn an_unlocked_machine_lists_the_tools_with_the_agent_property() {
    let on: BTreeSet<Module> = Module::ALL.into_iter().collect();
    let saved = Some((on, true));
    let call = move |_m: &str, _p: &str, _b: &str| v2_lib::mcp::tools_reply_or_saved(Err("down".into()), saved.clone());
    let list = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
    let v: Value = serde_json::from_str(&list).unwrap();
    for t in TOOLS {
        let tool = v["result"]["tools"].as_array().unwrap().iter().find(|x| x["name"] == t).unwrap_or_else(|| panic!("{t} missing"));
        assert!(tool["inputSchema"]["properties"]["agent"].is_object(), "{t}");
        let text = tool["description"].as_str().unwrap();
        assert!(!text.contains("http") && !text.to_lowercase().contains("cookie"), "{t}: {text}");
    }
    let delete = v["result"]["tools"].as_array().unwrap().iter().find(|x| x["name"] == "delete_cleanup_cycle").unwrap();
    assert_eq!(delete["inputSchema"]["required"], json!(["cycle_id"]));
}

#[test]
fn guide_topic_refused_while_locked() {
    let on = locked_set();
    let off = effective_disabled_for(&[], &on);
    assert_eq!(
        v2_lib::mcp::guide_refusal_for(Some("seeder"), &off, &on, false),
        Some(format!("The `seeder` guide is not available: {}.", NOT_AVAILABLE.trim_end_matches('.')))
    );
    assert!(!v2_lib::mcp::offered_topics(&off).contains(&"seeder"));
    let all: BTreeSet<Module> = Module::ALL.into_iter().collect();
    assert_eq!(v2_lib::mcp::guide_refusal_for(Some("seeder"), &effective_disabled_for(&[], &all), &all, true), None);
    assert!(v2_lib::mcp::offered_topics(&effective_disabled_for(&[], &all)).contains(&"seeder"));
    assert_eq!(v2_lib::mcp::guide_topic_module("seeder"), Ok(Some(Module::Seeder)));
}

#[test]
fn the_guide_topic_and_the_quick_rule() {
    use v2_lib::autorun::guide::{quick_rules_with, seeder_guide};
    let text = seeder_guide();
    assert!(text.lines().count() <= 40, "{} lines", text.lines().count());
    for needle in ["cleanup: [\"pms_cycles\"]", "{{seeder.cycle_prefix}}TCM", "{{run.tag}}", "get_cycle_cleanup", "dry_run", "delete_cleanup_cycle"] {
        assert!(text.contains(needle), "{needle}");
    }
    let rule = "Performance cycles you make must carry the tag from get_cycle_cleanup (scripts: cleanup pms_cycles); TCM deletes them when you finish.";
    assert!(quick_rules_with(true).contains(rule));
    assert!(!quick_rules_with(false).contains("get_cycle_cleanup"));
}

#[tokio::test]
async fn a_locked_route_answers_not_available() {
    let _extras = crate::serial::extras();
    for (m, p) in [("POST", "/seeder-cleanup"), ("POST", "/seeder-cycles"), ("POST", "/seeder-cycle-drop"), ("GET", "/seeder-guide")] {
        let a = v2_lib::ai_bridge::route(&v2_lib::ai_bridge::BridgeContext::default(), None, m, p, "{}", "t").await;
        assert_eq!(a, (404, NOT_AVAILABLE.to_string()), "{p}");
    }
}

#[tokio::test]
async fn tools_refused_as_tried_actions() {
    for t in TOOLS {
        let body = json!({ "action": { "kind": t } }).to_string();
        let (status, said) = crate::common::route_without_rules(&v2_lib::ai_bridge::BridgeContext::default(), None, "POST", "/autorun-try", &body, "t").await;
        assert_eq!(status, 400, "{t}: {said}");
        assert!(said.contains("is not an action kind"), "{t}: {said}");
    }
}

#[test]
fn ready_refusals_in_order() {
    let store = MemoryStore::default();
    let mut env = env_at("");
    env.test_environment = false;
    // Module off: the module's sentence, locked or not.
    assert_eq!(ready(&env, &store, false, false), Err(NOT_AVAILABLE.to_string()));
    assert_eq!(ready(&env, &store, false, true), Err(Module::Seeder.off_sentence_for(true)));
    // On, but not a test environment.
    assert_eq!(
        ready(&env, &store, true, true),
        Err("The seeder only works on an environment marked as a test environment.".to_string())
    );
    // A test environment with an address that is refused.
    env.test_environment = true;
    env.seeder.pms_address = "ftp://nope".into();
    let why = ready(&env, &store, true, true).unwrap_err();
    assert!(why.contains("must start with https://"), "{why}");
    // A good address, no key.
    env.seeder.pms_address = String::new();
    assert_eq!(ready(&env, &store, true, true), Err("Set the PMS seeder key on the environment's Seeder card first.".to_string()));
    // Everything there: the base and the key, neither named in a sentence.
    store.put(&seeder_key_target(ENV_ID), "KEY").unwrap();
    assert_eq!(ready(&env, &store, true, true), Ok(("https://pms.example.test/hr/pmsv10/seeder".to_string(), "KEY".to_string())));
}

#[tokio::test]
async fn the_cookie_header_joins_what_the_browser_holds_for_the_site() {
    let log = Arc::new(Mutex::new(vec![]));
    let mut b = browser(&log, None, false).unwrap();
    let header = site_cookie_header(&mut b.d, "https://pms.example.test/hr/pmsv10/seeder").await.unwrap();
    assert_eq!(header, "sid=abc; theme=dark");
    let (m, p) = &b.d.calls[0];
    assert_eq!(m, "Network.getCookies");
    assert_eq!(p["urls"], json!(["https://pms.example.test/hr/pmsv10/seeder"]));
}

#[tokio::test]
async fn get_cycle_cleanup_issues_one_tag_per_slot() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[], log.clone()).await;
    let dir = TempDir::new();
    let mut slot = browser(&log, None, true);

    let first = said(&get_cycle_cleanup_in(&mut slot, &cx(&dir, &server, 0)).await);
    let again = said(&get_cycle_cleanup_in(&mut slot, &cx(&dir, &server, 0)).await);
    let other = said(&get_cycle_cleanup_in(&mut slot, &cx(&dir, &server, 1)).await);

    assert_eq!(first["status"], "up", "{first}");
    assert_eq!(first["prefix"], PREFIX);
    let tag = first["tag"].as_str().unwrap();
    assert_eq!(tag.len(), 6);
    assert_eq!(first["name_pattern"], format!("{PREFIX}TCM <anything> {tag}"));
    assert_eq!(first["example"], format!("{PREFIX}TCM Cycle {tag}"));
    assert!(first["note"].as_str().unwrap().contains("deletes"), "{first}");
    assert_eq!(again["tag"], first["tag"]);
    assert_ne!(other["tag"], first["tag"]);

    let trace = trace_in(&dir);
    assert_eq!(trace.tags.len(), 2);
    assert!(trace.tags.iter().any(|t| t.owner == Owner::Session { slot: 0 }));
    assert!(trace.tags.iter().any(|t| t.owner == Owner::Session { slot: 1 }));
}

#[tokio::test]
async fn get_cycle_cleanup_says_why_it_is_not_up_and_issues_nothing() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/health")).respond_with(ResponseTemplate::new(302)).mount(&server).await;
    let dir = TempDir::new();
    let mut slot = browser(&log, None, true);
    let a = said(&get_cycle_cleanup_in(&mut slot, &cx(&dir, &server, 0)).await);
    assert_eq!(a["status"], "The site's session is not signed in or has expired. Sign in again, then retry.");
    assert!(a.get("tag").is_none(), "{a}");
    assert!(trace_in(&dir).tags.is_empty());

    // No key: the card's sentence, and still nothing issued.
    let mut no_key = cx(&dir, &server, 0);
    no_key.store = Arc::new(MemoryStore::default());
    let a = said(&get_cycle_cleanup_in(&mut slot, &no_key).await);
    assert_eq!(a["status"], "Set the PMS seeder key on the environment's Seeder card first.");
    assert!(trace_in(&dir).tags.is_empty());
}

#[tokio::test]
async fn tools_need_a_browser() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[], log).await;
    let dir = TempDir::new();
    let mut none: Option<Fake> = None;
    let (status, text) = get_cycle_cleanup_in(&mut none, &cx(&dir, &server, 0)).await;
    assert_eq!(status, 409, "{text}");
    assert!(text.contains("browser"), "{text}");
}

#[tokio::test]
async fn list_marks_each_cycle_by_whose_tag_it_carries() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let mine = open_tag(&mut trace, 0);
    let theirs = open_tag(&mut trace, 1);
    let old = open_tag(&mut trace, 2);
    trace.close(&old, 5);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let names = [
        (1, format!("{PREFIX}TCM Mine {mine}")),
        (2, format!("{PREFIX}TCM Theirs {theirs}")),
        (3, format!("{PREFIX}TCM Old {old}")),
        (4, format!("{PREFIX}TCM Stranger zzzzzz")),
        (5, format!("{PREFIX}Somebody's own cycle")),
    ];
    let refs: Vec<(i64, &str)> = names.iter().map(|(i, n)| (*i, n.as_str())).collect();
    let server = seeder(&refs, log.clone()).await;
    let mut slot = browser(&log, None, true);
    let a = said(&list_cleanup_cycles_in(&mut slot, &cx(&dir, &server, 0)).await);
    let cycles = a["cycles"].as_array().unwrap();
    let owners: Vec<(i64, String)> = cycles.iter().map(|c| (c["id"].as_i64().unwrap(), c["owner"].as_str().unwrap().to_string())).collect();
    assert_eq!(
        owners,
        vec![
            (1, "this session".to_string()),
            (2, "another TCM case or session".to_string()),
            (3, "closed".to_string())
        ]
    );
    assert_eq!(cycles[0]["name"], names[0].1);
    assert_eq!(cycles[0]["status"], "Open");
}

#[tokio::test]
async fn delete_dry_runs_deletes_and_refuses_what_is_not_ours() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    let name = format!("{PREFIX}TCM Cycle {tag}");
    trace.leftovers.push(Leftover { cycle_id: Some(10), name: name.clone(), tag: tag.clone(), reason: "refused".into(), at_ms: 2 });
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let foreign = format!("{PREFIX}TCM Cycle zzzzzz");
    let server = seeder(&[(10, &name), (11, &foreign)], log.clone()).await;
    let mut slot = browser(&log, None, true);
    let cx = cx(&dir, &server, 0);

    let dry = said(&delete_cleanup_cycle_in(&mut slot, &cx, r#"{"cycle_id":10,"dry_run":true}"#).await);
    assert_eq!(dry["dryRun"], true, "{dry}");
    assert!(log.lock().unwrap().iter().all(|l| !l.starts_with("delete")), "a dry run deleted");
    assert_eq!(trace_in(&dir).leftovers.len(), 1);

    let done = said(&delete_cleanup_cycle_in(&mut slot, &cx, r#"{"cycle_id":10}"#).await);
    assert_eq!(done["totalRows"], 7, "{done}");
    assert!(log.lock().unwrap().contains(&"delete 10".to_string()));
    let trace = trace_in(&dir);
    assert!(trace.leftovers.is_empty(), "the leftover it removed is still listed");
    assert_eq!(trace.deletions.len(), 1);
    assert_eq!(trace.deletions[0].cycle_id, 10);
    assert_eq!(trace.deletions[0].by, Owner::Session { slot: 0 });

    let refused = delete_cleanup_cycle_in(&mut slot, &cx, r#"{"cycle_id":11}"#).await;
    assert_eq!(refused, (409, "TCM only deletes the cycles it made.".to_string()));
    assert!(!log.lock().unwrap().contains(&"delete 11".to_string()));

    let bad = delete_cleanup_cycle_in(&mut slot, &cx, r#"{"dry_run":true}"#).await;
    assert_eq!(bad.0, 400, "{bad:?}");
    assert!(bad.1.contains("cycle_id"), "{bad:?}");
}

#[tokio::test]
async fn delete_and_record_keeps_the_trace_for_a_person_too() {
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    trace.close(&tag, 3);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let name = format!("{PREFIX}TCM Cycle {tag}");
    let server = seeder(&[(20, &name)], log).await;
    let api = v2_lib::seeder::client::HttpSeeder::new(server.uri(), "a=b".into(), "KEY".into());
    let r = delete_and_record(&api, dir.path(), ENV_ID, 20, false, Owner::Person, 99).await.unwrap();
    assert_eq!(r.cycle_id, 20);
    let trace = trace_in(&dir);
    assert_eq!(trace.deletions[0].by, Owner::Person);
    assert_eq!(trace.deletions[0].at_ms, 99);
}

#[tokio::test]
async fn ending_discovery_cleans_before_the_browser_closes() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[(30, &format!("{PREFIX}TCM Cycle {tag}"))], log.clone()).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 0)), true);

    let (status, _) = end_discovery_as(&mut slot, EndedBy::Person).await;
    assert_eq!(status, 200);
    assert!(slot.is_none(), "the browser was not closed");
    assert_eq!(*log.lock().unwrap(), ["cookies read", "delete 30", "closed"]);
    let trace = trace_in(&dir);
    assert!(trace.open_tags().is_empty(), "the tag is still open");
    assert_eq!(trace.deletions.len(), 1);
    assert_eq!(trace.deletions[0].by, Owner::Session { slot: 0 });
}

#[tokio::test]
async fn a_kept_browser_is_cleaned_before_it_is_kept() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[(31, &format!("{PREFIX}TCM Cycle {tag}"))], log.clone()).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 0)), true);

    end_discovery_as(&mut slot, EndedBy::AssistantKeeping).await;
    assert!(slot.is_some(), "the browser was meant to stay");
    assert_eq!(*log.lock().unwrap(), ["cookies read", "delete 31"]);
    assert!(trace_in(&dir).open_tags().is_empty());
}

#[tokio::test]
async fn closing_a_browser_cleans_up_first_whether_or_not_a_discovery_was_going() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 2);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[(32, &format!("{PREFIX}TCM Cycle {tag}"))], log.clone()).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 2)), false);

    assert!(close_browser_in(&mut slot).await);
    assert_eq!(*log.lock().unwrap(), ["cookies read", "delete 32", "closed"]);
}

#[tokio::test]
async fn ending_discovery_without_a_tag_calls_nothing() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    // Another slot's open tag is not this slot's to clean.
    let mut trace = Trace::default();
    open_tag(&mut trace, 1);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[], log.clone()).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 0)), true);

    end_discovery_as(&mut slot, EndedBy::Person).await;
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
    assert_eq!(*log.lock().unwrap(), ["closed"]);
    assert_eq!(trace_in(&dir).open_tags().len(), 1, "another slot's tag was touched");
}

#[tokio::test]
async fn a_browser_with_no_seeder_context_closes_as_before() {
    let log = Arc::new(Mutex::new(vec![]));
    let mut slot = browser(&log, None, true);
    end_discovery_as(&mut slot, EndedBy::Person).await;
    assert_eq!(*log.lock().unwrap(), ["closed"]);
}

#[tokio::test]
async fn a_clean_up_that_cannot_reach_the_seeder_still_ends_and_leaves_a_record() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/health")).respond_with(ResponseTemplate::new(302)).mount(&server).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 0)), true);

    end_discovery_as(&mut slot, EndedBy::Person).await;
    assert_eq!(*log.lock().unwrap(), ["cookies read", "closed"]);
    let trace = trace_in(&dir);
    assert!(trace.open_tags().is_empty(), "a stale tag would be reused by the next session");
    assert!(trace.leftovers.iter().any(|l| l.tag == tag), "{trace:?}");
}

#[tokio::test]
async fn clean_up_slot_never_errors_without_a_key() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    trace.tags.push(IssuedTag { tag: "aaaaaa".into(), owner: Owner::Person, issued_ms: 1, closed_ms: None });
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[], log.clone()).await;
    let mut b = browser(&log, None, true).unwrap();
    let env = env_at(&server.uri());
    clean_up_slot(&mut b.d, dir.path(), &env, &MemoryStore::default(), 0).await;
    let trace = trace_in(&dir);
    assert!(trace.leftovers.iter().any(|l| l.tag == tag && l.reason.contains("seeder key")), "{trace:?}");
    assert_eq!(trace.open_tags().len(), 1, "the person's tag is not this slot's");
}

#[tokio::test]
async fn resetting_a_browser_with_a_tag_and_no_discovery_cleans_before_the_reset() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let dir = TempDir::new();
    let mut trace = Trace::default();
    let tag = open_tag(&mut trace, 0);
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let server = seeder(&[(40, &format!("{PREFIX}TCM Cycle {tag}"))], log.clone()).await;
    let mut slot = browser(&log, Some(cx(&dir, &server, 0)), false);
    let root = tempfile::tempdir().unwrap();
    v2_lib::autorun::recipe::save_recipe(root.path(), "acme", "Web", &crate::common::menu_recipe()).unwrap();
    let quick = v2_lib::browser::timing::Timing { action_ms: 300, expect_ms: 300, nav_ms: 300, poll_ms: 20, highlight_ms: 0, lease_wait_ms: 300 };

    v2_lib::commands::autorun::reset_in_for_assistant(&mut slot, root.path(), "acme", "Web", &quick).await;
    let seen = log.lock().unwrap().clone();
    assert_eq!(&seen[..2], ["cookies read", "delete 40"], "{seen:?}");
    assert!(trace_in(&dir).open_tags().is_empty());
}

#[test]
fn the_given_rules_are_found_with_or_without_the_seeder_line() {
    use v2_lib::autorun::guide::quick_rules_with;
    for (seeder, tail) in [(false, "after"), (true, "after")] {
        let quick = quick_rules_with(seeder);
        let text = format!("before
{}
{tail}", quick.trim_end());
        let (at, end) = v2_lib::mcp::quick_rules_span(&text).unwrap();
        assert_eq!(format!("{}{}", &text[..at], &text[end..]), format!("before

{tail}"), "seeder {seeder}");
    }
    assert_eq!(v2_lib::mcp::quick_rules_span("no rules here"), None);
}
