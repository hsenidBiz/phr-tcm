//! The assistant lists the environments and switches to a test environment:
//! what the two routes answer, when a switch is refused, and how long the
//! answer waits for TCM's window to send the new environment's settings.
//!
//! The switch itself is the person's (`switch_with`, tested in
//! `bridge_per_env` and `autorun_env_switch`); a fake host stands in for the
//! app here. The agent registry is process-wide, so tests that call it take
//! `serial::agents()`, and any that move the Auto Test root `serial::autorun()`.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use v2_lib::ai_bridge::{
    environment_switch_with, environments_answer, route, BridgeContext, EnvSwitchHost, HostFuture,
    ENVIRONMENT_MOVED,
};
use v2_lib::autorun::agents::{self, AgentHeaders, AgentKey, Caller, OTHER_WORKING_MS};
use v2_lib::commands::ai_bridge::{push_context_with, release_writes, switch_settled};
use v2_lib::commands::environments::{move_bridge_to, SWITCH_BROWSER_SIGNED_IN, SWITCH_SUPERVISED_OPEN};
use v2_lib::db::credentials::MemoryStore;
use v2_lib::environments::{active_id, load_or_init, save_env, set_active, Environment};

const SHORT: Duration = Duration::from_millis(150);

fn known() -> Vec<String> {
    ["dev-read", "dev-login", "qa-read"].iter().map(|s| s.to_string()).collect()
}

fn env(name: &str, test: bool) -> Environment {
    Environment {
        id: String::new(),
        name: name.into(),
        start_url: "https://secret.example.test".into(),
        allowed_origins: vec![],
        db_id: "qa-read".into(),
        test_environment: test,
        test_prefix: "AUTOTEST".into(),
        db_auto_approve: false,
        password_expiry_query: String::new(),
        active_session_query: String::new(),
        reset_expired_passwords: false,
        account_lookup: Default::default(),
        seeder: Default::default(),
    }
}

struct Root {
    _dir: tempfile::TempDir,
    path: PathBuf,
    default: String,
    qa: String,
    live: String,
}

/// Default (active, not a test one), "QA East" (test) and "Live" (not test).
fn three() -> Root {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let default = load_or_init(&path, Some("dev-login")).unwrap().active;
    let id_of = |file: v2_lib::environments::EnvFile, name: &str| {
        file.environments.iter().find(|e| e.name == name).unwrap().id.clone()
    };
    let qa = id_of(save_env(&path, env("QA East", true), &known()).unwrap(), "QA East");
    let live = id_of(save_env(&path, env("Live", false), &known()).unwrap(), "Live");
    Root { _dir: dir, path, default, qa, live }
}

/// The app's side: switches the file, and says the window has caught up or not.
struct Host {
    root: PathBuf,
    asked: Mutex<Vec<(String, String)>>,
    refuse: Option<&'static str>,
    settles: AtomicBool,
    /// Switched to right after the asked one, as a person or another
    /// assistant would while this call waits.
    then: Option<String>,
}

impl Host {
    fn new(root: &Path) -> Self {
        Host { root: root.to_path_buf(), asked: Mutex::new(vec![]), refuse: None, settles: AtomicBool::new(true), then: None }
    }
    fn asked(&self) -> Vec<(String, String)> {
        self.asked.lock().unwrap().clone()
    }
}

impl EnvSwitchHost for Host {
    fn switch(&self, id: String, by: String) -> HostFuture<'_, Result<(), String>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push((id.clone(), by));
            if let Some(why) = self.refuse {
                return Err(why.to_string());
            }
            set_active(&self.root, &id)?;
            if let Some(next) = &self.then {
                set_active(&self.root, next)?;
            }
            Ok(())
        })
    }
    fn settled(&self, _id: &str) -> bool {
        self.settles.load(Ordering::SeqCst)
    }
}

fn caller(digit: char, name: Option<&str>) -> Caller {
    Caller::Agent(AgentKey { id: digit.to_string().repeat(32), name: name.map(str::to_string) })
}

/// The caller is connected (it has a label).
fn connect(who: &Caller, now_ms: u64) -> String {
    agents::note_call(who, &AgentHeaders::default(), now_ms).unwrap()
}

fn now() -> u64 {
    v2_lib::autorun::sessions::now_ms()
}

async fn switch(host: &Host, who: &Caller, root: &Path, allowed: bool, name: &str) -> (u16, String) {
    let body = json!({ "name": name }).to_string();
    environment_switch_with(host, who, root, allowed, SHORT, &body).await
}

fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|_| panic!("not JSON: {body}"))
}

// ------------------------------------------------------------ the list

#[test]
fn lists_names_and_flags_only() {
    let r = three();
    let (status, body) = environments_answer(&r.path, true);
    assert_eq!(status, 200, "{body}");
    let v = parsed(&body);
    assert_eq!(v["switching_allowed"], true);
    let list = v["environments"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    for e in list {
        let mut keys: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["active", "can_switch", "name", "test_environment"], "{e}");
    }
    let of = |name: &str| list.iter().find(|e| e["name"] == name).unwrap().clone();
    assert_eq!(of("Default")["active"], true);
    assert_eq!(of("Default")["can_switch"], false);
    assert_eq!(of("QA East")["can_switch"], true);
    assert_eq!(of("Live")["test_environment"], false);
    assert_eq!(of("Live")["can_switch"], false);
    for hidden in [r.default.as_str(), r.qa.as_str(), r.live.as_str(), "secret.example", "qa-read", "dev-login"] {
        assert!(!body.contains(hidden), "{hidden} is in {body}");
    }

    let off = parsed(&environments_answer(&r.path, false).1);
    assert_eq!(off["switching_allowed"], false);
    assert!(off["environments"].as_array().unwrap().iter().all(|e| e["can_switch"] == false));
}

// ------------------------------------------------------------ the switch

#[tokio::test]
async fn switches_by_name_ignoring_case_and_spaces() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let me = caller('a', None);
    let label = connect(&me, now());
    let (status, body) = switch(&host, &me, &r.path, true, "  qa east ").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(host.asked(), vec![(r.qa.clone(), label)]);
    assert!(body.contains("QA East"), "{body}");
}

#[tokio::test]
async fn an_unknown_name_lists_the_real_ones() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let (status, body) = switch(&host, &Caller::Default, &r.path, true, "Staging").await;
    assert_eq!(status, 404, "{body}");
    for name in ["Default", "QA East", "Live"] {
        assert!(body.contains(name), "{body}");
    }
    assert!(host.asked().is_empty());
    assert_eq!(load_or_init(&r.path, None).unwrap().environments.len(), 3);
}

#[tokio::test]
async fn already_active_is_a_plain_answer() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let (status, body) = switch(&host, &Caller::Default, &r.path, false, "default").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("already"), "{body}");
    assert!(host.asked().is_empty());
}

#[tokio::test]
async fn refused_when_the_toggle_is_off() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let (status, body) = switch(&host, &Caller::Default, &r.path, false, "QA East").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("turned off") && body.contains("AI Bridge tab"), "{body}");
    assert!(host.asked().is_empty());
}

#[tokio::test]
async fn refused_for_an_environment_not_marked_test() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let (status, body) = switch(&host, &Caller::Default, &r.path, true, "live").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("Live") && body.contains("Test environment"), "{body}");
    assert!(host.asked().is_empty());
}

#[tokio::test]
async fn refused_while_another_assistant_works() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    let me = caller('a', None);
    connect(&me, now());
    let other = caller('b', None);
    let label = connect(&other, now());
    agents::note_work(&other, "/autorun-try", now());
    let (status, body) = switch(&host, &me, &r.path, true, "QA East").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains(&label), "{body}");
    assert!(host.asked().is_empty());
}

#[tokio::test]
async fn not_refused_for_its_own_subagents_a_quiet_one_or_a_mere_poll() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let me = caller('a', None);
    let t = now();
    connect(&me, t);
    // The caller's own named subagent.
    let mine = caller('a', Some("healer"));
    connect(&mine, t);
    agents::note_work(&mine, "/autorun-try", t);
    // One that worked over two minutes ago, and still polls.
    let quiet = caller('b', None);
    connect(&quiet, t);
    agents::note_work(&quiet, "/autorun-try", t.saturating_sub(OTHER_WORKING_MS + 1_000));
    agents::note_work(&quiet, "/tools", t);
    // Ones that only ever listed tools, pinged or said goodbye.
    for (digit, path) in [('c', "/tools"), ('d', "/ping"), ('e', "/agent-bye"), ('f', "/tools?x=1")] {
        let poller = caller(digit, None);
        connect(&poller, t);
        agents::note_work(&poller, path, t);
    }
    assert_eq!(agents::other_working(&me, t), None);
    let host = Host::new(&r.path);
    let (status, body) = switch(&host, &me, &r.path, true, "QA East").await;
    assert_eq!(status, 200, "{body}");
}

/// The listener is what records work: a tool call counts, the connector's
/// list read does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_call_counts_as_work_through_the_listener_and_a_list_does_not() {
    let _a = crate::serial::agents();
    agents::clear();
    let shared = v2_lib::ai_bridge::BridgeState::new(BridgeContext::default(), "1.0.0".into());
    let (port, token) = v2_lib::ai_bridge::start_listener(shared, None, None).await.unwrap();
    let me = caller('a', None);
    let ask = move |id: char, method: &'static str, path: &'static str, token: String| {
        tokio::task::spawn_blocking(move || {
            let who = v2_lib::mcp::RelayedIdentity {
                agent_id: id.to_string().repeat(32),
                pid: None,
                client: None,
                folder: None,
            };
            v2_lib::mcp::with_relayed_identity(who, || v2_lib::mcp::send_to_bridge(port, &token, method, path, "")).unwrap()
        })
    };
    ask('b', "GET", "/tools", token.clone()).await.unwrap();
    assert_eq!(agents::other_working(&me, now()), None);
    ask('b', "GET", "/current-pbi", token).await.unwrap();
    assert!(agents::other_working(&me, now()).is_some());
    agents::clear();
}

#[tokio::test]
async fn a_host_refusal_is_passed_on_with_the_way_out() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    for why in [SWITCH_SUPERVISED_OPEN, SWITCH_BROWSER_SIGNED_IN] {
        let mut host = Host::new(&r.path);
        host.refuse = Some(why);
        let (status, body) = switch(&host, &Caller::Default, &r.path, true, "QA East").await;
        assert_eq!(status, 409, "{body}");
        assert!(body.starts_with(why), "{body}");
        assert!(body.contains("end_autorun_discovery") && body.contains("only the person"), "{body}");
    }
    let mut host = Host::new(&r.path);
    host.refuse = Some("something else");
    let (status, body) = switch(&host, &Caller::Default, &r.path, true, "QA East").await;
    assert_eq!((status, body.as_str()), (409, "something else"));
}

#[tokio::test]
async fn waits_until_the_window_has_sent_the_new_settings() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Arc::new(Host::new(&r.path));
    host.settles.store(false, Ordering::SeqCst);
    let later = Arc::clone(&host);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        later.settles.store(true, Ordering::SeqCst);
    });
    let body = json!({ "name": "QA East" }).to_string();
    let started = std::time::Instant::now();
    let (status, out) =
        environment_switch_with(&*host, &Caller::Default, &r.path, true, Duration::from_secs(5), &body).await;
    assert_eq!(status, 200, "{out}");
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert!(!out.contains("caught up"), "{out}");
}

#[tokio::test]
async fn says_so_when_it_has_not_in_time() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    let host = Host::new(&r.path);
    host.settles.store(false, Ordering::SeqCst);
    let (status, body) = switch(&host, &Caller::Default, &r.path, true, "QA East").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("some tools may be off until TCM's window has caught up"), "{body}");
}

/// Another switch lands while this one waits: the answer never claims the
/// app is on an environment it has left.
#[tokio::test]
async fn a_switch_that_was_overtaken_names_where_the_app_is_now() {
    let _a = crate::serial::agents();
    agents::clear();
    let r = three();
    for settles in [true, false] {
        set_active(&r.path, &r.default).unwrap();
        let mut host = Host::new(&r.path);
        host.then = Some(r.live.clone());
        host.settles.store(settles, Ordering::SeqCst);
        let (status, body) = switch(&host, &Caller::Default, &r.path, true, "QA East").await;
        assert_eq!(status, 409, "{body}");
        assert!(body.contains("Live") && body.contains("QA East"), "{body}");
    }
}

/// Read again under the switch's own locks, just before it moves anything.
#[test]
fn the_toggle_and_the_test_flag_are_checked_again_at_the_switch() {
    use v2_lib::ai_bridge::assistant_may_switch;
    let r = three();
    assert_eq!(assistant_may_switch(&r.path, &r.qa, true), Ok(()));
    assert!(assistant_may_switch(&r.path, &r.qa, false).unwrap_err().contains("turned off"));
    assert!(assistant_may_switch(&r.path, &r.live, true).unwrap_err().contains("Test environment"));
    assert!(assistant_may_switch(&r.path, "gone", true).is_err());
}

#[tokio::test]
async fn a_refused_check_stops_the_switch_before_anything_moves() {
    let _root = crate::serial::autorun();
    let r = three();
    let store = MemoryStore::default();
    let done = v2_lib::commands::environments::switch_checked_with(
        &r.path,
        &store,
        &r.qa,
        None,
        || Err("no".to_string()),
        || {},
    )
    .await;
    assert_eq!(done.map(|_| ()), Err("no".to_string()));
    assert_eq!(active_id(&r.path).unwrap(), r.default);
}

// ------------------------------------------------------- the window's push

#[test]
fn a_push_for_the_new_environment_marks_it_settled_and_a_stale_one_does_not() {
    let _root = crate::serial::autorun();
    let r = three();
    let store = MemoryStore::default();
    let ctx = Mutex::new(BridgeContext::default());
    push_context_with(&ctx, Some(&r.path), BridgeContext::default(), &r.default);
    assert!(switch_settled(&ctx, &r.default));

    move_bridge_to(&r.path, &store, &r.qa, Some(&ctx)).unwrap();
    assert!(!ctx.lock().unwrap().gate.pushed);
    release_writes(&ctx);
    assert!(!switch_settled(&ctx, &r.qa), "no push yet");

    push_context_with(&ctx, Some(&r.path), BridgeContext::default(), &r.default);
    assert!(!switch_settled(&ctx, &r.qa), "a push that was on its way for the old one");

    push_context_with(&ctx, Some(&r.path), BridgeContext::default(), &r.qa);
    assert!(switch_settled(&ctx, &r.qa));
    assert!(!switch_settled(&ctx, &r.default));
    // A stale push afterwards does not undo it.
    push_context_with(&ctx, Some(&r.path), BridgeContext::default(), &r.default);
    assert!(switch_settled(&ctx, &r.qa));
    // While writes are still held for the allow files, it is not settled.
    v2_lib::commands::ai_bridge::hold_writes(&mut ctx.lock().unwrap());
    assert!(!switch_settled(&ctx, &r.qa));
}

// ------------------------------------------------------------ the routes

#[tokio::test]
async fn the_routes_answer_through_the_bridge_even_for_a_context_that_has_moved() {
    let _root = crate::serial::autorun();
    let r = three();
    v2_lib::autorun::store::set_root(r.path.clone());
    let mut ctx = BridgeContext::default();
    ctx.gate.env_id = Some("another".into());

    let (status, body) = route(&ctx, None, "GET", "/autorun-environments", "", "1.0.0").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(parsed(&body)["environments"].as_array().unwrap().len(), 3);

    // No app behind the bridge: said, not "no such route".
    let (status, body) =
        route(&ctx, None, "POST", "/autorun-environment-switch", r#"{"name":"QA East"}"#, "1.0.0").await;
    assert_eq!(status, 503, "{body}");
}

#[test]
fn the_new_routes_use_no_browser() {
    use v2_lib::commands::autorun_slots::need_of;
    assert_eq!(need_of("GET", "/autorun-environments"), None);
    assert_eq!(need_of("POST", "/autorun-environment-switch"), None);
}

#[tokio::test]
async fn checking_a_sign_in_uses_the_database_of_one_environment() {
    let _root = crate::serial::autorun();
    let r = three();
    v2_lib::autorun::store::set_root(r.path.clone());
    let mut ctx = BridgeContext::default();
    ctx.gate.env_id = Some("another".into());
    let (status, body) = route(&ctx, None, "POST", "/autorun-check-sign-in", "{}", "1.0.0").await;
    assert_eq!((status, body.as_str()), (409, ENVIRONMENT_MOVED));
}

/// The tools and routes let an assistant list and switch, and nothing else.
#[test]
fn no_tool_changes_the_toggle_or_creates_an_environment() {
    let call = |_m: &str, _p: &str, _b: &str| -> Result<(u16, String), String> { Ok((200, r#"{"disabled":[],"modules":["writing_style","auto_run","api_templates","crystal_reports","db_access","playwright"]}"#.into())) };
    let resp = v2_lib::mcp::handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, "1.0.0", &call).unwrap();
    let tools = parsed(&resp)["result"]["tools"].as_array().unwrap().clone();
    let mut about: Vec<String> = tools
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .filter(|n| n.contains("environment") || n.contains("env_"))
        .collect();
    about.sort();
    assert_eq!(about, ["list_environments", "switch_environment"]);

    let source = format!(
        "{}{}",
        crate::mcp_source::folder_text("ai_bridge", &["rs"]),
        crate::mcp_source::mcp_source()
    );
    let mut paths: Vec<&str> = source
        .split('"')
        .filter(|s| s.starts_with('/') && s.contains("environment") && !s.contains(' '))
        .collect();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths, ["/autorun-environment-switch", "/autorun-environments"]);
    for forbidden in ["set_assistant_env_switch", "save_env", "remove_env", ".assistant_env_switch ="] {
        assert!(!source.contains(forbidden), "{forbidden} is reachable from the bridge");
    }
}

#[test]
fn a_settings_file_from_before_the_toggle_reads_as_on() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app-settings.json"), r#"{"beta_updates":true}"#).unwrap();
    let s = v2_lib::app_settings::load(dir.path());
    assert!(s.beta_updates && s.assistant_env_switch);
    assert!(v2_lib::app_settings::AppSettings::default().assistant_env_switch);
}
