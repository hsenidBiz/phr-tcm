//! Each assistant's recent tool calls (`autorun::recent_calls`): names and outcomes only, filed by
//! agent key, gone with the agent. Every test takes the agents lock.

use crate::serial;
use v2_lib::autorun::agents::{self, AgentHeaders, AgentKey, Sweep};
use v2_lib::autorun::recent_calls::{self, CallOutcome, KEPT};
use v2_lib::commands::autorun_slots::{agent_views, on_sweep};
use v2_lib::mcp::RelayedIdentity;
use v2_lib::mcp_relay;

const TOOL: &str = "get_current_pbi";
const T0: u64 = 1_000_000;

fn key(digit: char, name: Option<&str>) -> AgentKey {
    AgentKey { id: digit.to_string().repeat(32), name: name.map(str::to_string) }
}

fn fresh(k: &AgentKey) -> AgentKey {
    recent_calls::forget(k);
    k.clone()
}

fn register(k: &AgentKey, now: u64) -> String {
    let h = AgentHeaders { id: Some(k.id.clone()), pid: Some(4242), client: None, name: k.name.clone() };
    agents::note_call(&h.caller(), &h, now).expect("an agent is registered")
}

fn done(k: &AgentKey, tool: &str) {
    recent_calls::begin(k, tool, T0).expect("a tool of the app's").finish(true, T0 + 10);
}

#[test]
fn a_call_is_running_until_it_is_finished_and_keeps_its_time() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    let going = recent_calls::begin(&k, TOOL, T0).unwrap();
    let now = recent_calls::of(&k);
    assert_eq!((now[0].tool.as_str(), now[0].outcome, now[0].duration_ms), (TOOL, CallOutcome::Running, None));
    assert_eq!(now[0].started_ms, T0 as f64);
    going.finish(true, T0 + 250);
    let after = recent_calls::of(&k);
    assert_eq!((after[0].outcome, after[0].duration_ms), (CallOutcome::Done, Some(250)));
    recent_calls::begin(&k, TOOL, T0).unwrap().finish(false, T0 + 5);
    assert_eq!(recent_calls::of(&k)[0].outcome, CallOutcome::Failed);
}

#[test]
fn only_the_name_of_a_tool_the_app_offers_is_kept() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    for text in ["", "password123", "get_current_pbi ", "GET_CURRENT_PBI", "tools/call", "../secret"] {
        assert!(recent_calls::begin(&k, text, T0).is_none(), "{text:?}");
    }
    assert!(recent_calls::of(&k).is_empty());
}

#[test]
fn a_call_dropped_unfinished_is_failed() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    drop(recent_calls::begin(&k, TOOL, T0).unwrap());
    let calls = recent_calls::of(&k);
    assert_eq!(calls[0].outcome, CallOutcome::Failed);
    assert!(calls[0].duration_ms.is_some());
}

#[test]
fn a_panic_while_a_call_is_going_leaves_it_failed() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    let caught = std::panic::catch_unwind(|| {
        let _going = recent_calls::begin(&k, TOOL, T0).unwrap();
        panic!("the call blew up");
    });
    assert!(caught.is_err());
    assert_eq!(recent_calls::of(&k)[0].outcome, CallOutcome::Failed);
}

#[test]
fn the_newest_come_first_and_only_a_few_are_kept() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    for _ in 0..KEPT + 2 {
        done(&k, TOOL);
    }
    done(&k, "get_guide");
    let calls = recent_calls::of(&k);
    assert_eq!(calls.len(), KEPT);
    assert_eq!(calls[0].tool, "get_guide");
    assert!(calls.windows(2).all(|w| w[0].id > w[1].id), "newest first");
}

#[test]
fn a_running_call_outlasts_older_finished_ones() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    let slow = recent_calls::begin(&k, "get_guide", T0).unwrap();
    for _ in 0..KEPT + 3 {
        done(&k, TOOL);
    }
    let calls = recent_calls::of(&k);
    assert_eq!(calls.len(), KEPT);
    assert_eq!((calls[KEPT - 1].tool.as_str(), calls[KEPT - 1].outcome), ("get_guide", CallOutcome::Running));
    slow.finish(true, T0 + 1);
    assert_eq!(recent_calls::of(&k)[KEPT - 1].outcome, CallOutcome::Done);
}

#[test]
fn with_every_slot_running_the_oldest_goes_and_its_end_changes_nothing() {
    let _g = serial::agents();
    let k = fresh(&key('a', None));
    let mut going: Vec<_> = (0..=KEPT).map(|_| recent_calls::begin(&k, TOOL, T0).unwrap()).collect();
    assert_eq!(recent_calls::of(&k).len(), KEPT);
    going.remove(0).finish(false, T0 + 1);
    assert!(recent_calls::of(&k).iter().all(|c| c.outcome == CallOutcome::Running));
}

#[test]
fn agents_and_subagents_keep_their_own_calls_and_a_goodbye_takes_them_all() {
    let _g = serial::agents();
    let (main, sub, other) = (fresh(&key('a', None)), fresh(&key('a', Some("writer"))), fresh(&key('b', None)));
    done(&main, TOOL);
    done(&sub, "get_guide");
    done(&other, TOOL);
    assert_eq!(recent_calls::of(&main).len(), 1);
    assert_eq!(recent_calls::of(&sub)[0].tool, "get_guide");
    recent_calls::forget_session(&main.id);
    assert!(recent_calls::of(&main).is_empty() && recent_calls::of(&sub).is_empty());
    assert_eq!(recent_calls::of(&other).len(), 1);
}

#[tokio::test]
async fn gone_quiet_and_forgotten_agents_lose_their_calls() {
    let _g = serial::agents();
    agents::clear();
    let keys = [fresh(&key('c', None)), fresh(&key('d', None)), fresh(&key('e', None))];
    for k in &keys {
        done(k, TOOL);
    }
    let [ended, quiet, forgotten] = keys.clone();
    on_sweep(&Sweep { newly_gone: vec![ended], quiet: vec![quiet], forgotten: vec![forgotten], ..Sweep::default() }).await;
    for k in &keys {
        assert!(recent_calls::of(k).is_empty(), "{k:?}");
    }
    // One that called again since the sweep looked is still working: it keeps them.
    let back = fresh(&key('f', None));
    register(&back, T0);
    done(&back, TOOL);
    on_sweep(&Sweep { quiet: vec![back.clone()], ..Sweep::default() }).await;
    assert_eq!(recent_calls::of(&back).len(), 1);
    agents::clear();
}

#[test]
fn an_assistant_that_takes_a_number_inherits_no_calls() {
    let _g = serial::agents();
    agents::clear();
    let (first, second) = (fresh(&key('1', None)), fresh(&key('2', None)));
    assert_eq!(register(&first, T0), "Assistant 1");
    done(&first, TOOL);
    let views = agent_views(T0);
    assert_eq!(views[0].recent_calls.len(), 1);
    // Nothing in a finished or a running call moves by itself.
    assert_eq!(agent_views(T0 + 1_000)[0].recent_calls, views[0].recent_calls);
    agents::note_bye(&first.id, T0);
    assert_eq!(register(&second, T0 + 1), "Assistant 1");
    assert!(agent_views(T0 + 1)[0].recent_calls.is_empty());
    agents::clear();
}

// ---------------------------------------------------------------------------
// What the relay records
// ---------------------------------------------------------------------------

const TOOLS_ON: &str = r#"{"disabled":[],"modules":["db_access","writing_style","auto_run","api_templates","playwright","crystal_reports"],"unlocked":true}"#;

fn identity(k: &AgentKey) -> RelayedIdentity {
    RelayedIdentity { agent_id: k.id.clone(), pid: None, client: None, folder: None }
}

fn relayed(message: serde_json::Value) -> String {
    serde_json::json!({ "session": "s-recent-calls", "message": message }).to_string()
}

fn tool_call(tool: &str, args: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": tool, "arguments": args } })
}

/// A bridge that answers every route with `status`.
fn bridge(status: u16) -> impl Fn(&str, &str, &str) -> Result<(u16, String), String> {
    move |_: &str, path: &str, _: &str| {
        Ok(if path == "/tools" { (200, TOOLS_ON.to_string()) } else { (status, "SECRET-RESULT".to_string()) })
    }
}

#[test]
fn a_relayed_call_is_recorded_with_its_outcome_and_nothing_else() {
    let _g = serial::agents();
    let k = fresh(&key('7', None));
    let args = serde_json::json!({ "note": "SECRET-ARGUMENT" });
    mcp_relay::answer(&relayed(tool_call(TOOL, args.clone())), identity(&k), &bridge(200)).unwrap();
    mcp_relay::answer(&relayed(tool_call(TOOL, args)), identity(&k), &bridge(500)).unwrap();
    let calls = recent_calls::of(&k);
    assert_eq!(calls.iter().map(|c| c.outcome).collect::<Vec<_>>(), [CallOutcome::Failed, CallOutcome::Done]);
    assert!(calls.iter().all(|c| c.tool == TOOL && c.duration_ms.is_some()));
    let shown = serde_json::to_string(&calls).unwrap();
    assert!(!shown.contains("SECRET") && !shown.contains(&k.id), "{shown}");
}

#[test]
fn a_call_is_filed_under_the_subagent_it_names_while_it_runs() {
    let _g = serial::agents();
    let main = fresh(&key('8', None));
    let sub = fresh(&key('8', Some("writer")));
    let seen = std::cell::RefCell::new(Vec::new());
    let watching = |m: &str, path: &str, b: &str| {
        if path != "/tools" {
            seen.borrow_mut().extend(recent_calls::of(&sub));
        }
        bridge(200)(m, path, b)
    };
    let message = tool_call(TOOL, serde_json::json!({ "agent": "  writer  " }));
    mcp_relay::answer(&relayed(message), identity(&main), &watching).unwrap();
    assert_eq!(seen.borrow()[0].outcome, CallOutcome::Running);
    assert_eq!(recent_calls::of(&sub)[0].outcome, CallOutcome::Done);
    assert!(recent_calls::of(&main).is_empty());
}

#[test]
fn other_messages_and_refused_names_record_nothing() {
    let _g = serial::agents();
    let k = fresh(&key('9', None));
    for message in [
        serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "tools/call", "params": { "name": TOOL, "arguments": {} } }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        tool_call("made_up_tool", serde_json::json!({})),
        tool_call(TOOL, serde_json::json!({ "agent": 5 })),
    ] {
        mcp_relay::answer(&relayed(message), identity(&k), &bridge(200)).unwrap();
    }
    assert!(recent_calls::of(&k).is_empty(), "{:?}", recent_calls::of(&k));
}

#[test]
fn a_relayed_call_that_panics_is_left_failed() {
    let _g = serial::agents();
    let k = fresh(&key('0', None));
    let blows_up = |_: &str, path: &str, _: &str| -> Result<(u16, String), String> {
        if path == "/tools" {
            return Ok((200, TOOLS_ON.to_string()));
        }
        panic!("the route blew up")
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        mcp_relay::answer(&relayed(tool_call(TOOL, serde_json::json!({}))), identity(&k), &blows_up)
    }));
    assert!(caught.is_err());
    assert_eq!(recent_calls::of(&k)[0].outcome, CallOutcome::Failed);
}
