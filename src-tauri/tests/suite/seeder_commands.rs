//! The Seeder card's commands: gated like the module, answering only from a
//! browser signed in to the environment, and deleting only what a clean-up
//! left behind. A fake browser and a mock seeder stand in for the real ones.

use crate::autorun_discovery::TempDir;
use crate::common::ScriptedDriver;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use v2_lib::ai_bridge::{DiscoveryBrowser, DiscoveryParts};
use v2_lib::autorun::lease::Held;
use v2_lib::commands::autorun::{DiscoveryState, GuardOwner};
use v2_lib::commands::seeder::{
    clear_key_gated, delete_cycle_in, find_leftovers_in, leftover_cycles, set_key_gated, test_connection_in, trace_view, trace_with,
    NOT_A_LEFTOVER, SIGN_IN_FIRST,
};
use v2_lib::db::{MemoryStore, SecretStore};
use v2_lib::environments::{load_or_init, seeder_key_target, Environment};
use v2_lib::modules::{Module, NOT_AVAILABLE};
use v2_lib::seeder::trace::{load, save, trace_path, Deletion, IssuedTag, Leftover, Owner, Trace};
use v2_lib::seeder::types::CycleSummary;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const PREFIX: &str = "QA-AUTO ";
const ENV_ID: &str = "env-aaaaaaaa";
const STARTED: u64 = 1_000;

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

fn store_with_key() -> MemoryStore {
    let store = MemoryStore::default();
    store.put(&seeder_key_target(ENV_ID), "KEY").unwrap();
    store
}

fn json_body(v: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(v.to_string(), "application/json")
}

/// A seeder with `cycles`; every real delete is noted in `log` as "delete <id>".
async fn seeder(cycles: &[(i64, &str)], log: Arc<Mutex<Vec<String>>>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(json_body(json!({ "status": "ok", "version": "1.2", "namePrefix": PREFIX })))
        .mount(&server)
        .await;
    let list: Vec<Value> = cycles.iter().map(|(id, n)| json!({ "id": id, "name": n, "status": "Open" })).collect();
    Mock::given(method("GET")).and(path("/cycles")).respond_with(json_body(json!({ "cycles": list }))).mount(&server).await;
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
            json_body(json!({
                "cycleId": id, "name": name, "status": "Open", "dryRun": dry, "totalRows": 7,
                "deleted": [ { "table": "Cycle", "rows": 7 } ], "detached": []
            }))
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
    fn close(self) {}
}

fn browser(signed_in: bool) -> Option<Fake> {
    let d = ScriptedDriver::new(|m, _p| {
        if m == "Network.getCookies" {
            return Ok(json!({ "cookies": [ { "name": "sid", "value": "abc" } ] }));
        }
        Ok(json!({}))
    });
    Some(Fake {
        d,
        lease: Held::supervised(),
        account: signed_in.then(|| "someone".to_string()),
        discovery: None,
        guarded_case: None,
        guard_owner: None,
    })
}

fn tag(t: &str, owner: Owner, issued: u64, closed: Option<u64>) -> IssuedTag {
    IssuedTag { tag: t.into(), owner, issued_ms: issued, closed_ms: closed }
}

/// Three tags: `aaaaaa` closed, `bbbbbb` open from before this start and
/// `cccccc` open and current. `dddddd` is never issued here.
fn trace_with_tags() -> Trace {
    Trace {
        tags: vec![
            tag("aaaaaa", Owner::Session { slot: 0 }, 100, Some(200)),
            tag("bbbbbb", Owner::CaseRun { run: "r".into(), case_id: 4 }, 300, None),
            tag("cccccc", Owner::Person, 2_000, None),
        ],
        deletions: vec![],
        leftovers: vec![],
    }
}

fn names() -> Vec<(i64, String)> {
    vec![
        (1, format!("{PREFIX}TCM Cycle aaaaaa")),
        (2, format!("{PREFIX}TCM Cycle bbbbbb")),
        (3, format!("{PREFIX}TCM Cycle cccccc")),
        (4, format!("{PREFIX}TCM Cycle dddddd")),
        (5, "A tester's own cycle".to_string()),
    ]
}

fn pairs(n: &[(i64, String)]) -> Vec<(i64, &str)> {
    n.iter().map(|(i, s)| (*i, s.as_str())).collect()
}

fn seed_trace(dir: &TempDir) {
    save(&trace_path(dir.path(), ENV_ID), &trace_with_tags()).unwrap();
}

#[test]
fn leftovers_are_closed_tags_and_open_ones_from_before_this_start() {
    let cycles: Vec<CycleSummary> = names().into_iter().map(|(id, name)| CycleSummary { id, name, status: "Open".into() }).collect();
    let got: Vec<i64> = leftover_cycles(&cycles, PREFIX, &trace_with_tags(), STARTED).iter().map(|c| c.id).collect();
    // 1 closed, 2 open but older than this start; 3 is current, 4 never issued, 5 not TCM's.
    assert_eq!(got, vec![1, 2]);
}

#[tokio::test]
async fn every_command_refuses_while_the_module_is_off() {
    let dir = TempDir::new();
    let store = store_with_key();
    let env = env_at("");
    // Locked: the machine-wide sentence that names nothing.
    {
        let _extras = crate::serial::extras();
        assert_eq!(test_connection_in(false, &mut browser(true), &env, true, &store).await, Err(NOT_AVAILABLE.to_string()));
        assert_eq!(trace_with(false, dir.path(), ENV_ID, STARTED).await, Err(NOT_AVAILABLE.to_string()));
        assert_eq!(
            find_leftovers_in(false, &mut browser(true), &env, true, &store, dir.path(), STARTED).await,
            Err(NOT_AVAILABLE.to_string())
        );
        assert_eq!(
            delete_cycle_in(false, &mut browser(true), &env, true, &store, dir.path(), STARTED, 1.0, true, 5).await,
            Err(NOT_AVAILABLE.to_string())
        );
        assert_eq!(set_key_gated(false, dir.path(), &store, ENV_ID, "k"), Err(NOT_AVAILABLE.to_string()));
        assert_eq!(clear_key_gated(false, dir.path(), &store, ENV_ID), Err(NOT_AVAILABLE.to_string()));
    }
    // Unlocked but switched off: the module's own sentence.
    let _on = crate::serial::crystal_on();
    let off = Module::Seeder.off_sentence_for(true);
    assert_eq!(off, "Seeder is switched off in Modules");
    assert_eq!(test_connection_in(false, &mut browser(true), &env, true, &store).await, Err(off.clone()));
    assert_eq!(trace_with(false, dir.path(), ENV_ID, STARTED).await, Err(off.clone()));
    assert_eq!(find_leftovers_in(false, &mut browser(true), &env, true, &store, dir.path(), STARTED).await, Err(off.clone()));
    assert_eq!(
        delete_cycle_in(false, &mut browser(true), &env, true, &store, dir.path(), STARTED, 1.0, true, 5).await,
        Err(off.clone())
    );
    assert_eq!(set_key_gated(false, dir.path(), &store, ENV_ID, "k"), Err(off.clone()));
    assert_eq!(clear_key_gated(false, dir.path(), &store, ENV_ID), Err(off));
}

#[test]
fn the_key_commands_work_once_the_module_is_on() {
    let dir = TempDir::new();
    let id = load_or_init(dir.path(), None).unwrap().active;
    let store = MemoryStore::default();
    set_key_gated(true, dir.path(), &store, &id, "  secret  ").unwrap();
    assert_eq!(store.get(&seeder_key_target(&id)).unwrap().as_deref(), Some("secret"));
    clear_key_gated(true, dir.path(), &store, &id).unwrap();
    assert_eq!(store.get(&seeder_key_target(&id)).unwrap(), None);
}

#[test]
fn the_trace_view_carries_no_secret_and_no_address() {
    let mut trace = trace_with_tags();
    trace.leftovers.push(Leftover { cycle_id: Some(9), name: "n".into(), tag: "aaaaaa".into(), reason: "The cycle would not go.".into(), at_ms: 5 });
    for i in 0..60 {
        trace.deletions.push(Deletion { cycle_id: i, name: format!("c{i}"), total_rows: 3, at_ms: i as u64, by: Owner::Person });
    }
    let view = trace_view(&trace, STARTED);
    assert_eq!(view.deletions.len(), 50);
    assert_eq!(view.deletions[0].cycle_id, 59.0, "the latest first");
    assert_eq!(view.deletions[0].by, "you");
    assert_eq!(view.open_tags.len(), 2);
    assert!(view.open_tags.iter().find(|t| t.tag == "bbbbbb").unwrap().from_earlier_start);
    assert!(!view.open_tags.iter().find(|t| t.tag == "cccccc").unwrap().from_earlier_start);
    let text = serde_json::to_string(&view).unwrap().to_lowercase();
    for banned in ["key", "cookie", "http", "token", "body"] {
        assert!(!text.contains(banned), "{banned} in {text}");
    }
}

#[tokio::test]
async fn test_connection_needs_a_signed_in_browser_of_the_active_environment() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[], log).await;
    let env = env_at(&server.uri());
    let store = store_with_key();
    let mut none: Option<Fake> = None;
    assert_eq!(test_connection_in(true, &mut none, &env, true, &store).await, Err(SIGN_IN_FIRST.to_string()));
    assert_eq!(test_connection_in(true, &mut browser(false), &env, true, &store).await, Err(SIGN_IN_FIRST.to_string()));
    assert_eq!(test_connection_in(true, &mut browser(true), &env, false, &store).await, Err(SIGN_IN_FIRST.to_string()));
}

#[tokio::test]
async fn test_connection_says_up_with_the_prefix_and_version() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[], log).await;
    let status = test_connection_in(true, &mut browser(true), &env_at(&server.uri()), true, &store_with_key()).await.unwrap();
    assert!(status.up);
    assert_eq!(status.prefix, PREFIX);
    assert_eq!(status.version, "1.2");
    assert!(!status.message.contains("http"));
}

#[tokio::test]
async fn test_connection_without_a_key_is_down_with_the_sentence_that_says_what_to_do() {
    let _on = crate::serial::crystal_on();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[], log).await;
    let status = test_connection_in(true, &mut browser(true), &env_at(&server.uri()), true, &MemoryStore::default()).await.unwrap();
    assert!(!status.up);
    assert_eq!(status.message, "Set the PMS seeder key on the environment's Seeder card first.");
}

#[tokio::test]
async fn find_leftovers_lists_only_what_a_clean_up_left() {
    let _on = crate::serial::crystal_on();
    let dir = TempDir::new();
    seed_trace(&dir);
    let log = Arc::new(Mutex::new(vec![]));
    let n = names();
    let server = seeder(&pairs(&n), log).await;
    let got = find_leftovers_in(true, &mut browser(true), &env_at(&server.uri()), true, &store_with_key(), dir.path(), STARTED)
        .await
        .unwrap();
    assert_eq!(got.iter().map(|c| c.id).collect::<Vec<_>>(), vec![2.0, 1.0], "newest first");
}

#[tokio::test]
async fn delete_dry_runs_then_deletes_and_records_the_person() {
    let _on = crate::serial::crystal_on();
    let dir = TempDir::new();
    seed_trace(&dir);
    let log = Arc::new(Mutex::new(vec![]));
    let n = names();
    let server = seeder(&pairs(&n), log.clone()).await;
    let env = env_at(&server.uri());
    let store = store_with_key();

    let dry = delete_cycle_in(true, &mut browser(true), &env, true, &store, dir.path(), STARTED, 2.0, true, 50).await.unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.total_rows, 7.0);
    assert!(log.lock().unwrap().is_empty(), "a dry run deletes nothing");
    assert!(load(&trace_path(dir.path(), ENV_ID)).deletions.is_empty());

    let real = delete_cycle_in(true, &mut browser(true), &env, true, &store, dir.path(), STARTED, 2.0, false, 60).await.unwrap();
    assert!(!real.dry_run);
    assert_eq!(log.lock().unwrap().clone(), vec!["delete 2".to_string()]);
    let trace = load(&trace_path(dir.path(), ENV_ID));
    assert_eq!(trace.deletions.len(), 1);
    assert_eq!(trace.deletions[0].by, Owner::Person);
    assert_eq!(trace.deletions[0].total_rows, 7);
}

#[tokio::test]
async fn delete_refuses_a_cycle_that_is_not_a_leftover() {
    let _on = crate::serial::crystal_on();
    let dir = TempDir::new();
    seed_trace(&dir);
    let log = Arc::new(Mutex::new(vec![]));
    let n = names();
    let server = seeder(&pairs(&n), log.clone()).await;
    let env = env_at(&server.uri());
    let store = store_with_key();
    // 3 is a running tag, 4 was never issued, 5 is somebody's, 99 does not exist.
    for id in [3.0, 4.0, 5.0, 99.0] {
        let r = delete_cycle_in(true, &mut browser(true), &env, true, &store, dir.path(), STARTED, id, false, 60).await;
        assert_eq!(r, Err(NOT_A_LEFTOVER.to_string()), "{id}");
    }
    let r = delete_cycle_in(true, &mut browser(true), &env, true, &store, dir.path(), STARTED, 1.5, false, 60).await;
    assert_eq!(r, Err("That is not a cycle number.".to_string()));
    assert!(log.lock().unwrap().is_empty(), "nothing was deleted");
}

#[tokio::test]
async fn the_trace_is_read_only_for_an_environment_in_the_list() {
    let _on = crate::serial::crystal_on();
    let dir = TempDir::new();
    let id = load_or_init(dir.path(), None).unwrap().active;
    assert!(trace_with(true, dir.path(), &id, STARTED).await.is_ok());
    // A planted file one folder up must stay unread.
    std::fs::write(dir.path().join("x.json"), "{}").unwrap();
    for bad in ["../x", "..", "env-nope", ""] {
        assert_eq!(
            trace_with(true, dir.path(), bad, STARTED).await,
            Err("That environment is not there any more.".to_string()),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn find_leftovers_drops_what_no_longer_exists_live() {
    let _on = crate::serial::crystal_on();
    let dir = TempDir::new();
    let mut trace = trace_with_tags();
    let left = |cycle_id: Option<i64>, tag: &str| Leftover { cycle_id, name: "n".into(), tag: tag.into(), reason: "r".into(), at_ms: 5 };
    trace.leftovers = vec![
        left(Some(1), "aaaaaa"), // still live: stays
        left(Some(9), "aaaaaa"), // gone from the site: dropped
        left(None, "bbbbbb"),    // its tag has no live cycle: dropped
        left(None, "cccccc"),    // a current tag with nothing live: dropped
    ];
    save(&trace_path(dir.path(), ENV_ID), &trace).unwrap();
    let log = Arc::new(Mutex::new(vec![]));
    let server = seeder(&[(1, "QA-AUTO TCM Cycle aaaaaa")], log).await;
    let got = find_leftovers_in(true, &mut browser(true), &env_at(&server.uri()), true, &store_with_key(), dir.path(), STARTED)
        .await
        .unwrap();
    assert_eq!(got.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1.0]);
    let after = load(&trace_path(dir.path(), ENV_ID));
    assert_eq!(after.leftovers.iter().map(|l| (l.cycle_id, l.tag.as_str())).collect::<Vec<_>>(), vec![(Some(1), "aaaaaa")]);
    let open: Vec<&str> = after.open_tags().iter().map(|t| t.tag.as_str()).collect();
    assert_eq!(open, vec!["cccccc"], "an earlier start's tag with nothing live is closed; the current one is left alone");
}

#[test]
fn a_browser_session_is_not_called_an_assistant() {
    let view = trace_view(&trace_with_tags(), STARTED);
    let owners: Vec<&str> = view.open_tags.iter().map(|t| t.owner.as_str()).collect();
    assert_eq!(owners, vec!["a case run", "you"]);
    let mut t = trace_with_tags();
    t.tags[1].owner = Owner::Session { slot: 0 };
    let view = trace_view(&t, STARTED);
    assert_eq!(view.open_tags[0].owner, "a browser session");
}
