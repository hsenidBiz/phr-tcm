//! No-save scripts (run safety §1): which requests are saves, what the
//! case says when one is stopped, the CDP client answering every paused
//! request at once, and the runner failing the case.
//!
//! The browser half is proven against real Edge in `browser_live.rs`
//! (`a_no_save_case_*`); this file holds the pure rules and the fakes.

use crate::common;
use serde_json::json;
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use v2_lib::ai_bridge::{try_case_id, try_in, TRY_NEEDS_CASE};
use v2_lib::autorun::edits::check_edits;
use v2_lib::autorun::guide::autorun_guide;
use v2_lib::autorun::nav::{load_nav, set_save_words, view};
use v2_lib::autorun::patterns::{classify, ErrorClass};
use v2_lib::autorun::replay::{propose, run_case, MODULE_STEP};
use v2_lib::autorun::transient::is_transient;
use v2_lib::autorun::{CaseRecord, CaseScript, StepRecord};
use v2_lib::browser::actions::ActionOutcome;
use v2_lib::browser::cdp::{Cdp, CdpError, Transport};
use v2_lib::browser::save_guard::{
    adds, blocked, check_words, click_saves, element_saves, fetch_enable_all_params, key_submits, let_through_line, verdict, fetch_enable_params, is_blocked, is_save, path_of, setup_failed,
    SAVE_WORDS, TYPED_REFUSED, UNPAUSED_TYPES, WORD_SAVES,
};
use v2_lib::browser::locator::{LocatorStep, Target};
use v2_lib::browser::timing::Timing;
use v2_lib::commands::autorun::guard_for_case;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

const SENTENCE: &str =
    "this script must not save, but the page tried to send POST /api/Save - it was stopped before it reached the server";

// ---------------------------------------------------------------- is_save

#[test]
fn every_writing_method_with_every_save_word_is_a_save() {
    for method in ["POST", "PUT", "PATCH", "DELETE", "post", "Put"] {
        for word in SAVE_WORDS {
            let url = format!("https://hr.example/api/Cycle{}Now", word.to_uppercase());
            assert!(is_save(method, &url, &[]), "{method} {url} should be a save");
        }
    }
}

/// A create or an insert is a save, as a word of its own: `POST
/// /api/.../create` once went through untouched. A read that only holds the
/// letters (`GetCreatedLeaves`, `createdBy`, `/recreate`) is not.
#[test]
fn create_and_insert_are_saves_as_words_of_their_own() {
    for url in [
        "https://hr.example/api/leave/create",
        "https://hr.example/api/Leave/CreateCycle?x=1",
        "https://hr.example/api/leave/create-cycle",
        "https://hr.example/api/employee/insertRow",
        "https://hr.example/api/employee/insert",
        "https://hr.example/api/InsertRow",
        "https://hr.example/api/APICreate",
        "https://hr.example/api/leave.create",
    ] {
        assert!(is_save("POST", url, &[]), "{url} went through");
    }
    for url in [
        "https://hr.example/api/GetCreatedLeaves",
        "https://hr.example/api/leave?createdBy=7",
        "https://hr.example/api/leave/createdBy",
        "https://hr.example/api/recreate",
        "https://hr.example/api/reinserted",
    ] {
        assert!(!is_save("POST", url, &[]), "{url} was stopped");
    }
    assert!(!is_save("GET", "https://hr.example/api/leave/create", &[]));
}

/// "add" stops a path segment that starts with the word, never one that
/// only contains the letters: an address book or a padding setting is read
/// with a POST in some applications.
#[test]
fn add_is_a_save_only_as_a_word_of_its_own() {
    for url in [
        "https://hr.example/api/employee/add",
        "https://hr.example/api/Employee/AddEmployee",
        "https://hr.example/api/addLeave",
        "https://hr.example/api/add-leave",
        "https://hr.example/api/add_leave",
        "https://hr.example/api/ADD/1",
        "https://hr.example/api/Add2",
    ] {
        assert!(is_save("POST", url, &[]), "{url} went through");
        assert!(adds(&path_of(url)), "{url}");
    }
    for url in [
        "https://hr.example/api/address/search",
        "https://hr.example/api/AddressBook/list",
        "https://hr.example/api/padding",
        "https://hr.example/api/loadAll",
        "https://hr.example/api/search?add=1",
        "https://hr.example/api/addresses",
        "https://hr.example/api/ADDRESS",
        "https://hr.example/api/ADDRESSES/list",
    ] {
        assert!(!is_save("POST", url, &[]), "{url} was stopped");
    }
    assert!(!is_save("GET", "https://hr.example/api/employee/add", &[]));
    // A project cannot take it on as its own: it is already built in.
    assert!(check_words(&words(&["add"])).is_err());
    assert!(check_words(&words(&["create"])).is_err());
    assert!(check_words(&words(&["insert"])).is_err());
}

#[test]
fn a_reading_method_is_never_a_save() {
    for method in ["GET", "HEAD", "OPTIONS", "get"] {
        assert!(!is_save(method, "https://hr.example/api/Save", &[]), "{method}");
        assert!(!is_save(method, "https://hr.example/api/search", &words(&["search"])), "{method}");
    }
}

#[test]
fn a_writing_method_without_a_save_word_goes_through() {
    assert!(!is_save("POST", "https://hr.example/api/Search", &[]));
    assert!(!is_save("PUT", "https://hr.example/hr/leave/apply", &[]));
}

#[test]
fn the_query_and_the_fragment_are_left_out() {
    assert!(!is_save("POST", "https://hr.example/api/Search?then=save&x=update", &[]));
    assert!(!is_save("POST", "https://hr.example/api/Search#save", &[]));
    assert!(is_save("POST", "https://hr.example/api/SAVE?q=1", &[]));
}

#[test]
fn the_host_is_left_out() {
    assert!(!is_save("POST", "https://save.example/api/Search", &[]));
    assert!(!is_save("POST", "https://update-server:8080/api/Search", &[]));
}

#[test]
fn a_project_pattern_blocks_its_own_path_ignoring_case() {
    assert!(is_save("POST", "https://hr.example/api/Search", &words(&["search"])));
    assert!(is_save("POST", "https://hr.example/api/Search", &words(&["  SEARCH "])));
    assert!(is_save("PATCH", "https://hr.example/hr/Recalculate/7", &words(&["recalc"])));
    assert!(!is_save("POST", "https://hr.example/api/Search", &words(&["", "  "])), "a blank pattern matches nothing");
}

#[test]
fn the_path_of_an_address_has_no_host_query_or_fragment() {
    assert_eq!(path_of("https://hr.example:8443/api/Save?token=secret#x"), "/api/Save");
    assert_eq!(path_of("http://127.0.0.1:5000"), "/");
}

// ---------------------------------------------------------------- the sentence

#[test]
fn the_sentence_names_the_method_and_the_path_only() {
    let s = blocked("post", "http://127.0.0.1:61234/api/Save?token=hunter2");
    assert_eq!(s, SENTENCE);
    assert!(!s.contains("127.0.0.1") && !s.contains("hunter2"), "{s}");
    assert!(is_blocked(&s));
    assert!(!is_blocked("step 1: clicked button \"Save\""));
}

#[test]
fn the_setup_refusal_says_why() {
    assert_eq!(setup_failed("Fetch.enable was refused"), "the no-save guard could not be set up: Fetch.enable was refused");
}

// ---------------------------------------------------------------- project words

#[test]
fn project_words_are_kept_trimmed_lowercased_and_once() {
    assert_eq!(check_words(&words(&[" Recalc ", "SEARCH", "recalc"])).unwrap(), words(&["recalc", "search"]));
}

#[test]
fn a_project_word_is_refused_when_it_cannot_work() {
    assert!(check_words(&words(&["  "])).unwrap_err().contains("blank"));
    assert!(check_words(&words(&["save"])).unwrap_err().contains("already a built-in save word"));
    assert!(check_words(&words(&["a b"])).unwrap_err().contains("space"));
    assert!(check_words(&words(&["x?y"])).unwrap_err().contains("query"));
    assert!(check_words(&words(&[&"x".repeat(61)])).unwrap_err().contains("at most 60"));
}

#[test]
fn the_project_words_live_in_its_settings_file_and_its_view_shows_both_lists() {
    let dir = tempfile::tempdir().unwrap();
    let nav = set_save_words(dir.path(), "acme", "PMS", &words(&["Recalc"])).unwrap();
    assert_eq!(nav.save_words, words(&["recalc"]));
    assert_eq!(load_nav(dir.path(), "acme", "PMS").unwrap().save_words, words(&["recalc"]));
    let v = view(&nav);
    assert_eq!(v.save_words, words(&["recalc"]));
    let mut built_in: Vec<String> = SAVE_WORDS.iter().map(|w| w.to_string()).collect();
    built_in.extend(WORD_SAVES.iter().map(|w| w.to_string()));
    assert_eq!(v.built_in_save_words, built_in);
    // Removing goes through the same call.
    let nav = set_save_words(dir.path(), "acme", "PMS", &[]).unwrap();
    assert!(nav.save_words.is_empty());
    // A refused list leaves the file as it was.
    set_save_words(dir.path(), "acme", "PMS", &words(&["keep"])).unwrap();
    assert!(set_save_words(dir.path(), "acme", "PMS", &words(&["save"])).is_err());
    assert_eq!(load_nav(dir.path(), "acme", "PMS").unwrap().save_words, words(&["keep"]));
}

#[test]
fn the_baseline_is_kept_per_project_and_tidied() {
    use v2_lib::autorun::nav::{set_protected, ProtectedKind, ProtectedRecord};
    let rec = |kind, name: &str| ProtectedRecord { kind, name: name.to_string() };
    let dir = tempfile::tempdir().unwrap();
    let nav = set_protected(
        dir.path(),
        "acme",
        "PMS",
        &[
            rec(ProtectedKind::GoalGroup, "  Customer Focus "),
            rec(ProtectedKind::GoalGroup, "customer focus"),
            rec(ProtectedKind::Cycle, "Customer Focus"),
            rec(ProtectedKind::Other, "   "),
        ],
    )
    .unwrap();
    let kept = vec![rec(ProtectedKind::GoalGroup, "Customer Focus"), rec(ProtectedKind::Cycle, "Customer Focus")];
    assert_eq!(nav.protected, kept);
    assert_eq!(load_nav(dir.path(), "acme", "PMS").unwrap().protected, kept);
    assert_eq!(view(&nav).protected, kept);
    // Another project has its own, and the project's save words are untouched.
    assert!(load_nav(dir.path(), "acme", "Other").unwrap().protected.is_empty());
    set_save_words(dir.path(), "acme", "PMS", &words(&["recalc"])).unwrap();
    assert_eq!(load_nav(dir.path(), "acme", "PMS").unwrap().protected, kept);
    // Replaced as a whole; an empty list clears it.
    assert!(set_protected(dir.path(), "acme", "PMS", &[]).unwrap().protected.is_empty());
    assert_eq!(load_nav(dir.path(), "acme", "PMS").unwrap().save_words, words(&["recalc"]));
    // The kind is stored as its snake_case name.
    set_protected(dir.path(), "acme", "PMS", &[rec(ProtectedKind::ProficiencyScale, "Scale")]).unwrap();
    let text = std::fs::read_to_string(v2_lib::autorun::nav::nav_path(dir.path(), "acme", "PMS")).unwrap();
    assert!(text.contains("\"proficiency_scale\""), "{text}");
}

#[test]
fn a_settings_file_without_save_words_loads_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = v2_lib::autorun::nav::nav_path(dir.path(), "acme", "PMS");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{ "direct_urls": false, "modules": [] }"#).unwrap();
    let nav = load_nav(dir.path(), "acme", "PMS").unwrap();
    assert!(nav.save_words.is_empty());
    assert!(!nav.direct_urls);
}

// ---------------------------------------------------------------- the CDP client

struct FakeTransport {
    incoming: VecDeque<String>,
    sent: Vec<String>,
    /// The first frame sent for this method never finishes writing - a
    /// write a deadline then cuts short.
    stall_once: Option<&'static str>,
    /// Once a frame for this method is sent, this frame arrives - how a
    /// test says "the page answers the command only once the save it waits
    /// on was answered".
    release_on: Option<(&'static str, String)>,
}

impl FakeTransport {
    fn new(frames: &[&str]) -> Self {
        FakeTransport {
            incoming: frames.iter().map(|f| f.to_string()).collect(),
            sent: vec![],
            stall_once: None,
            release_on: None,
        }
    }
}

impl Transport for FakeTransport {
    async fn send(&mut self, text: String) -> Result<(), String> {
        if self.stall_once.is_some_and(|m| text.contains(m)) {
            self.stall_once = None;
            std::future::pending::<()>().await;
        }
        if self.release_on.as_ref().is_some_and(|(m, _)| text.contains(m)) {
            if let Some((_, frame)) = self.release_on.take() {
                self.incoming.push_back(frame);
            }
        }
        self.sent.push(text);
        Ok(())
    }
    async fn recv(&mut self) -> Option<Result<String, String>> {
        match self.incoming.pop_front() {
            Some(f) => Some(Ok(f)),
            // Silent, not closed: `idle` must wait out its time.
            None => {
                std::future::pending::<()>().await;
                None
            }
        }
    }
}

fn paused(id: &str, method: &str, url: &str) -> String {
    json!({ "method": "Fetch.requestPaused", "params": {
        "requestId": id, "resourceType": "XHR",
        "request": { "method": method, "url": url, "headers": {} }
    } })
    .to_string()
}

fn sent(cdp: &Cdp<FakeTransport>) -> Vec<serde_json::Value> {
    cdp.transport().sent.iter().map(|s| serde_json::from_str(s).unwrap()).collect()
}

fn answer_to(cdp: &Cdp<FakeTransport>, request_id: &str) -> Option<serde_json::Value> {
    sent(cdp).into_iter().find(|f| f["params"]["requestId"] == request_id)
}

/// A client guarded with these words: the bypass and `Fetch.enable` took
/// ids 1 and 2, so its next frame is 3.
async fn guarded(patterns: &[&str]) -> Cdp<FakeTransport> {
    let mut cdp = Cdp::over(FakeTransport::new(&[r#"{"id":1,"result":{}}"#, r#"{"id":2,"result":{}}"#]));
    cdp.guard_saves(&words(patterns)).await.unwrap();
    cdp
}

#[tokio::test]
async fn guarding_bypasses_service_workers_then_intercepts_every_request_that_can_save() {
    let cdp = guarded(&["recalc"]).await;
    let f = sent(&cdp);
    assert_eq!(f[0]["method"], "Network.setBypassServiceWorker");
    assert_eq!(f[0]["params"]["bypass"], true);
    assert_eq!(f[1]["method"], "Fetch.enable");
    assert_eq!(f[1]["params"]["patterns"][0]["urlPattern"], "*");
    assert_eq!(f[1]["params"]["patterns"][0]["requestStage"], "Request");
    assert_eq!(f[1]["params"], fetch_enable_params());
    assert!(cdp.is_guarding_saves());
}

/// Every resource type CDP's `Network.ResourceType` has, as Edge 155's own
/// protocol lists it.
const CDP_RESOURCE_TYPES: [&str; 19] = [
    "Document", "Stylesheet", "Image", "Media", "Font", "Script", "TextTrack", "XHR", "Fetch", "Prefetch",
    "EventSource", "WebSocket", "Manifest", "SignedExchange", "Ping", "CSPViolationReport", "Preflight", "FedCM",
    "Other",
];

/// Only requests that can save are paused: every type that can carry a
/// POST (a form post is a `Document`, a beacon a `Ping`), and none a page
/// only reads. A pattern with no type would pause everything again.
#[test]
fn the_fetch_patterns_hold_save_capable_types_only() {
    let params = fetch_enable_params();
    let patterns = params["patterns"].as_array().expect("patterns");
    let types: Vec<&str> = patterns
        .iter()
        .map(|p| p["resourceType"].as_str().expect("a pattern with no type pauses every request"))
        .collect();
    for t in ["Document", "XHR", "Fetch", "Ping", "EventSource", "Other"] {
        assert!(types.contains(&t), "{t} is not paused: {types:?}");
    }
    for t in UNPAUSED_TYPES {
        assert!(!types.contains(&t), "{t} is paused: {types:?}");
    }
    for t in ["Image", "Stylesheet", "Script", "Font", "Media", "Manifest", "TextTrack", "WebSocket", "CSPViolationReport"] {
        assert!(!types.contains(&t), "{t} is paused: {types:?}");
    }
    // Edge refuses the whole `Fetch.enable` over a `FedCM` pattern, which
    // would leave every Must not save case Blocked (`browser_live`).
    assert!(!types.contains(&"FedCM"), "{types:?}");
    for t in &types {
        assert!(CDP_RESOURCE_TYPES.contains(t), "{t} is not a CDP resource type");
    }
    let mut once = types.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), types.len(), "a type twice: {types:?}");
    for p in patterns {
        assert_eq!(p["urlPattern"], "*");
        assert_eq!(p["requestStage"], "Request");
    }
}

fn paused_as(id: &str, kind: &str, method: &str, url: &str) -> String {
    json!({ "method": "Fetch.requestPaused", "params": {
        "requestId": id, "resourceType": kind, "frameId": "F-main",
        "request": { "method": method, "url": url, "headers": {} }
    } })
    .to_string()
}

/// Review focus 3: with static files no longer paused, a form post (a
/// `Document` POST) and a `navigator.sendBeacon` (a `Ping`) on a Must not
/// save case are still paused and stopped, a page read still goes through,
/// and the log names neither the host nor the query.
#[tokio::test]
async fn a_beacon_and_a_form_post_are_still_blocked() {
    let _log = crate::serial::log_tail();
    let mut cdp = guarded(&[]).await;
    let types: Vec<String> = sent(&cdp)[1]["params"]["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["resourceType"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(types.iter().any(|t| t == "Document") && types.iter().any(|t| t == "Ping"), "{types:?}");
    let frames = [
        paused_as("form", "Document", "POST", "https://hr.example/api/Save?token=x"),
        paused_as("beacon", "Ping", "POST", "https://hr.example/api/update/beacon?k=v"),
        paused_as("read", "Document", "GET", "https://hr.example/api/Save"),
        r#"{"id":3,"result":{"done":true}}"#.to_string(),
    ];
    cdp.transport_mut().incoming.extend(frames);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();

    for id in ["form", "beacon"] {
        let a = answer_to(&cdp, id).unwrap_or_else(|| panic!("{id} was never answered"));
        assert_eq!(a["method"], "Fetch.failRequest", "{id} went through");
        assert_eq!(a["params"]["errorReason"], "BlockedByClient");
    }
    assert_eq!(answer_to(&cdp, "read").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked().as_deref(), Some(SENTENCE), "the form post is what the case reports");
    assert_eq!(
        cdp.take_saves_stopped(),
        vec![("POST".to_string(), "/api/Save".to_string()), ("POST".to_string(), "/api/update/beacon".to_string())]
    );
    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    let stopped: Vec<&String> = lines.iter().filter(|l| l.starts_with("Auto Test stopped a save")).collect();
    assert!(stopped.iter().any(|l| l.ends_with("POST /api/update/beacon")), "{lines:?}");
    assert!(stopped.iter().all(|l| !l.contains("hr.example") && !l.contains('?')), "{stopped:?}");
}

/// Fail closed: a browser that will not bypass its service workers is not
/// guarded at all, and interception is never even asked for.
#[tokio::test]
async fn a_refused_service_worker_bypass_leaves_the_client_unguarded() {
    let mut cdp = Cdp::over(FakeTransport::new(&[r#"{"id":1,"error":{"code":-32000,"message":"nope"}}"#]));
    let err = cdp.guard_saves(&[]).await.unwrap_err();
    assert!(err.to_string().contains("Network.setBypassServiceWorker") && err.to_string().contains("nope"), "{err}");
    assert!(!cdp.is_guarding_saves());
    assert_eq!(sent(&cdp).len(), 1, "Fetch.enable was asked for anyway");
}

/// Fail closed: the typed patterns refused and then the catch-all
/// refused too leaves the client unguarded, with the catch-all's reason.
#[tokio::test]
async fn a_refused_interception_is_an_error_and_leaves_the_client_unguarded() {
    let _log = crate::serial::log_tail();
    let mut cdp = Cdp::over(FakeTransport::new(&[
        r#"{"id":1,"result":{}}"#,
        r#"{"id":2,"error":{"code":-32000,"message":"no types"}}"#,
        r#"{"id":3,"error":{"code":-32000,"message":"nope"}}"#,
    ]));
    let err = cdp.guard_saves(&[]).await.unwrap_err();
    assert!(err.to_string().contains("nope"), "{err}");
    assert!(!cdp.is_guarding_saves());
    let f = sent(&cdp);
    assert_eq!(f.len(), 3, "{f:?}");
    assert_eq!(f[2]["method"], "Fetch.enable");
    assert_eq!(f[2]["params"], fetch_enable_all_params());

    // Review fix 1: a refusal the catch-all failed on too is no refusal of
    // the request types: nothing says so, and the next guard asks for the
    // typed patterns again.
    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    assert!(!lines.iter().any(|l| *l == format!("{TYPED_REFUSED}no types")), "{lines:?}");
    cdp.transport_mut().incoming.extend([r#"{"id":4,"result":{}}"#.to_string(), r#"{"id":5,"result":{}}"#.to_string()]);
    cdp.guard_saves(&[]).await.unwrap();
    let f = sent(&cdp);
    assert_eq!(f[4]["method"], "Fetch.enable");
    assert_eq!(f[4]["params"], fetch_enable_params());
}

/// A browser that does not know one of the request types refuses the
/// typed patterns: it is guarded with the catch-all instead, said once in
/// the log with no address, a save is still stopped, and the next guard on
/// the same browser goes straight to the catch-all.
#[tokio::test]
async fn a_browser_that_refuses_a_request_type_is_guarded_by_the_catch_all() {
    let _log = crate::serial::log_tail();
    let why = "Unknown resource type in fetch filter: 'Ping'";
    let refused = json!({ "id": 2, "error": { "code": -32000, "message": why } }).to_string();
    let mut cdp = Cdp::over(FakeTransport::new(&[r#"{"id":1,"result":{}}"#, &refused, r#"{"id":3,"result":{}}"#]));
    cdp.guard_saves(&[]).await.expect("the catch-all was not tried");
    assert!(cdp.is_guarding_saves());
    let f = sent(&cdp);
    assert_eq!(f[1]["params"], fetch_enable_params());
    assert_eq!(f[2]["method"], "Fetch.enable");
    assert_eq!(f[2]["params"], fetch_enable_all_params());

    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/api/Save?token=x"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
    assert_eq!(cdp.take_save_blocked().as_deref(), Some(SENTENCE));

    // Guarded again on the same browser: the catch-all at once.
    let next = sent(&cdp).iter().map(|f| f["id"].as_u64().unwrap()).max().unwrap() + 1;
    cdp.transport_mut().incoming.extend((next..next + 3).map(|id| json!({ "id": id, "result": {} }).to_string()));
    cdp.stop_guarding_saves().await.unwrap();
    cdp.guard_saves(&[]).await.unwrap();
    let enables: Vec<serde_json::Value> =
        sent(&cdp).into_iter().filter(|f| f["method"] == "Fetch.enable").map(|f| f["params"].clone()).collect();
    assert_eq!(enables.len(), 3, "{enables:?}");
    assert_eq!(enables[2], fetch_enable_all_params());

    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    let line = format!("{TYPED_REFUSED}{why}");
    assert_eq!(lines.iter().filter(|l| **l == line).count(), 1, "not said exactly once: {lines:?}");
    assert!(lines.iter().filter(|l| l.starts_with(TYPED_REFUSED)).all(|l| !l.contains("hr.example") && !l.contains('?')));
}

/// Every paused request is answered inside the event handling, while
/// another call waits for its own reply - and that reply still arrives.
#[tokio::test]
async fn paused_requests_are_answered_while_a_call_waits() {
    let mut cdp = guarded(&["search"]).await;
    let frames = [
        paused("r1", "POST", "https://hr.example/api/Save?token=x"),
        paused("r2", "GET", "https://hr.example/api/Save"),
        paused("r3", "POST", "https://hr.example/api/Search"),
        paused("r4", "POST", "https://hr.example/api/List"),
        r#"{"id":3,"result":{"done":true}}"#.to_string(),
    ];
    cdp.transport_mut().incoming.extend(frames);
    let got = cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(got["done"], true, "the call's own reply still came back");

    let r1 = answer_to(&cdp, "r1").expect("the save was never answered");
    assert_eq!(r1["method"], "Fetch.failRequest");
    assert_eq!(r1["params"]["errorReason"], "BlockedByClient");
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(answer_to(&cdp, "r3").unwrap()["method"], "Fetch.failRequest", "the project word blocks it");
    assert_eq!(answer_to(&cdp, "r4").unwrap()["method"], "Fetch.continueRequest");
    // Every answer has its own id, none reused from the call.
    let ids: Vec<u64> = sent(&cdp).iter().map(|f| f["id"].as_u64().unwrap()).collect();
    let mut unique = ids.clone();
    unique.dedup();
    assert_eq!(ids, unique);

    // The first save is what the case reports, once.
    assert_eq!(cdp.take_save_blocked().as_deref(), Some(SENTENCE));
    assert_eq!(cdp.take_save_blocked(), None);
}

/// Every save the guard stops is kept, by method and path - never the host
/// or the query - for a mapping run to count, apart from the one sentence
/// a case reports.
#[tokio::test]
async fn every_stopped_save_is_kept_by_method_and_path() {
    let mut cdp = guarded(&[]).await;
    let frames = [
        paused("r1", "POST", "https://hr.example/api/Save?token=x"),
        paused("r2", "GET", "https://hr.example/api/Save"),
        paused("r3", "delete", "https://hr.example/api/Delete/7#top"),
        paused("r4", "POST", "https://hr.example/api/List"),
        r#"{"id":3,"result":{}}"#.to_string(),
    ];
    cdp.transport_mut().incoming.extend(frames);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(
        cdp.take_saves_stopped(),
        vec![("POST".to_string(), "/api/Save".to_string()), ("DELETE".to_string(), "/api/Delete/7".to_string())]
    );
    assert!(cdp.take_saves_stopped().is_empty(), "handed over twice");
    assert_eq!(cdp.take_save_blocked().as_deref(), Some(SENTENCE), "the case's sentence is still there");
}

/// Minor (a): a call's deadline that cuts the answer to a paused request
/// short mid-write never leaves the request paused - the answer is written
/// again before the next frame goes out.
#[tokio::test]
async fn an_answer_a_deadline_cut_short_is_sent_again() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().stall_once = Some("Fetch.continueRequest");
    cdp.transport_mut().incoming.push_back(paused("r1", "GET", "https://hr.example/app.js"));
    let cut = cdp.call_within("Runtime.evaluate", json!({}), Duration::from_millis(50)).await;
    assert!(matches!(cut, Err(CdpError::Timeout { .. })), "{cut:?}");
    assert!(answer_to(&cdp, "r1").is_none(), "the stalled write finished after all");
    // The call after it writes the answer first.
    cdp.transport_mut().incoming.push_back(r#"{"id":5,"result":{}}"#.to_string());
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    let f = sent(&cdp);
    let answer = f.iter().position(|x| x["params"]["requestId"] == "r1").expect("never answered");
    let call = f.iter().position(|x| x["id"] == 5).unwrap();
    assert!(answer < call, "the answer went after the next call: {f:?}");
    assert_eq!(f[answer]["method"], "Fetch.continueRequest");
}

#[tokio::test]
async fn an_unguarded_client_continues_a_paused_request_rather_than_leave_it() {
    let mut cdp = Cdp::over(FakeTransport::new(&[
        &paused("r1", "POST", "https://hr.example/api/Save"),
        r#"{"id":1,"result":{}}"#,
    ]));
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);
}

#[tokio::test]
async fn a_held_guard_lets_a_sign_in_save_through_and_records_nothing() {
    let mut cdp = guarded(&[]).await;
    // The sign-in page is the page on screen when the hold is asked for.
    cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
    read_waiting(&mut cdp).await;
    cdp.hold_saves(true);
    // The hold takes effect once the browser has answered a command sent
    // after it was asked for (`a_save_paused_before_the_hold_*` below).
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    // The login is sent by the sign-in page itself, which the browser says
    // (its request's document); a save the browser cannot place is stopped.
    cdp.transport_mut().incoming.extend([
        sent_by("n1", "L-signin", "https://hr.example/Account/SubmitLogin"),
        paused_from("r1", "https://hr.example/Account/SubmitLogin", "XHR", "n1"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);
    cdp.hold_saves(false);
    // The continue for r1 took id 5, so this call is 6.
    cdp.transport_mut().incoming.extend([
        paused("r2", "POST", "https://hr.example/api/Save"),
        r#"{"id":6,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.failRequest");
}

/// Between calls - a wait loop's pause - a guarded client keeps reading,
/// so a paused request is not left waiting for the next call.
#[tokio::test]
async fn a_guarded_client_answers_paused_requests_while_it_idles() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(paused("r1", "GET", "https://hr.example/app.js"));
    cdp.idle(Duration::from_millis(60)).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
}

/// An unguarded client idles as it always did: a plain sleep that reads
/// nothing (Review Focus 5).
#[tokio::test]
async fn an_unguarded_client_idles_without_reading() {
    let mut cdp = Cdp::over(FakeTransport::new(&[]));
    cdp.transport_mut().incoming.push_back(paused("r1", "GET", "https://hr.example/app.js"));
    let began = std::time::Instant::now();
    cdp.idle(Duration::from_millis(40)).await;
    assert!(began.elapsed() >= Duration::from_millis(40));
    assert!(cdp.transport().sent.is_empty());
    assert_eq!(cdp.transport().incoming.len(), 1);
}

#[tokio::test]
async fn stopping_the_guard_switches_interception_off() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
    cdp.stop_guarding_saves().await.unwrap();
    assert_eq!(sent(&cdp)[2]["method"], "Fetch.disable");
    assert!(!cdp.is_guarding_saves());
}

/// Minor (b): a browser that refuses to stop intercepting is still guarded
/// - its paused saves are still stopped, not continued.
#[tokio::test]
async fn a_refused_stop_keeps_the_guard_answering() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"error":{"code":-32000,"message":"busy"}}"#.to_string());
    assert!(cdp.stop_guarding_saves().await.is_err());
    assert!(cdp.is_guarding_saves());
    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/api/Save"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
}

/// Minor (d): the supervised browser's between-commands reader. It answers
/// a request paused while no command runs, and ends - clearing its flag -
/// once the slot is empty.
#[tokio::test]
async fn the_between_commands_reader_answers_and_ends_with_the_browser() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(paused("r1", "GET", "https://hr.example/poll"));
    let slot = tokio::sync::Mutex::new(Some(cdp));
    let running = AtomicBool::new(true);
    let reader = v2_lib::commands::autorun::keep_answering(
        &slot,
        &running,
        |c: &mut Cdp<FakeTransport>| c,
        Duration::from_millis(10),
        Duration::from_millis(5),
    );
    let closer = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        slot.lock().await.take().expect("the browser was taken early")
    };
    let ((), cdp) = tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(reader, closer) })
        .await
        .expect("the reader never ended");
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert!(!running.load(Ordering::SeqCst), "the reader ended without clearing its flag");
}

#[tokio::test]
async fn the_between_commands_reader_ends_when_the_guard_is_lifted() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cdp = Cdp::over(FakeTransport::new(&[]));
    let slot = tokio::sync::Mutex::new(Some(cdp));
    let running = AtomicBool::new(true);
    tokio::time::timeout(
        Duration::from_secs(5),
        v2_lib::commands::autorun::keep_answering(&slot, &running, |c: &mut Cdp<FakeTransport>| c, Duration::from_millis(5), Duration::from_millis(5)),
    )
    .await
    .expect("an unguarded browser kept the reader going");
    assert!(!running.load(Ordering::SeqCst));
}

// ---------------------------------------------------------------- classes and proposals

#[test]
fn a_blocked_save_has_its_own_class() {
    let class = classify(SENTENCE, None);
    assert_eq!(class, ErrorClass::SaveBlocked);
    assert_eq!(class.key(), "no-save");
}

fn no_save_script(steps: serde_json::Value) -> CaseScript {
    serde_json::from_value(json!({ "case_id": 7, "title": "t", "no_save": true, "steps": steps })).unwrap()
}

fn one_click() -> serde_json::Value {
    json!([{ "step_number": 1, "actions": [
        { "kind": "click", "selector": "#save" },
        { "kind": "check_text", "value": "Saved" }
    ] }])
}

#[test]
fn a_blocked_save_proposes_failed_and_is_never_retried() {
    let script = no_save_script(one_click());
    let steps = vec![StepRecord {
        step_number: 1,
        outcomes: vec![ActionOutcome::failed(SENTENCE), ActionOutcome::failed("not run: the page tried to save")],
        screenshot: None,
        downloads: vec![],
        tab: None,
        dialog: None,
        components: Vec::new(), duration_ms: None,
    }];
    let p = propose(&script, &steps, None, false);
    assert_eq!(p.verdict, "Failed");
    assert_eq!(p.reason, format!("step 1: {SENTENCE}"));
    let record = CaseRecord { video: None, video_marks: None,
        bugs: vec![],
        case_id: 7,
        title: "t".into(),
        verdict: String::new(),
        note: String::new(),
        steps,
        proposed: "Failed".into(),
        reason: p.reason,
        duration_ms: None,
        account: None,
        retried: None,
        notice: None, built: Vec::new(), not_listed: Vec::new(), closed_errors: Default::default(),
        product_bugs: Vec::new(),
        page_errors_seen: 0, phases: None, cleanup: None,
    };
    assert_eq!(is_transient(&record, Some(&script)), None);
}

/// A save fired while the run took the case to its module is still the
/// case failing, not a run that could not start it.
#[test]
fn a_save_blocked_on_the_way_to_the_module_proposes_failed() {
    let script = no_save_script(one_click());
    let steps = vec![StepRecord { step_number: MODULE_STEP, outcomes: vec![ActionOutcome::failed(SENTENCE)], screenshot: None, downloads: vec![], tab: None, dialog: None, components: Vec::new(), duration_ms: None }];
    let p = propose(&script, &steps, None, false);
    assert_eq!(p.verdict, "Failed");
    assert!(p.reason.ends_with(SENTENCE), "{}", p.reason);
}

// ---------------------------------------------------------------- the repair gate and the editor

#[test]
fn a_repair_cannot_turn_must_not_save_off() {
    let old = no_save_script(one_click());
    let mut new = old.clone();
    new.no_save = false;
    let why = check_edits(&old, &new, None).unwrap_err();
    assert!(why.contains("Must not save"), "{why}");
}

#[test]
fn a_repair_may_turn_must_not_save_on() {
    let mut old = no_save_script(one_click());
    old.no_save = false;
    let mut new = old.clone();
    new.no_save = true;
    assert_eq!(check_edits(&old, &new, None), Ok(()));
}

#[test]
fn a_person_saving_from_the_editor_may_turn_it_off() {
    let dir = tempfile::tempdir().unwrap();
    let old = no_save_script(one_click());
    v2_lib::autorun::store::save_script(dir.path(), &old).unwrap();
    let mut new = old.clone();
    new.no_save = false;
    v2_lib::commands::autorun::save_script_from_editor(dir.path(), "acme", "PMS", new).unwrap();
    let back = v2_lib::autorun::store::load_script(dir.path(), 7).unwrap().unwrap();
    assert!(!back.no_save);
}

#[test]
fn the_flag_is_written_only_when_it_is_on() {
    let mut s = no_save_script(one_click());
    assert!(serde_json::to_string(&s).unwrap().contains("\"no_save\":true"));
    s.no_save = false;
    assert!(!serde_json::to_string(&s).unwrap().contains("no_save"));
    let old: CaseScript = serde_json::from_value(json!({ "case_id": 1, "title": "t", "steps": [] })).unwrap();
    assert!(!old.no_save, "an old script file loads as before");
}

#[test]
fn the_guide_tells_the_assistant_about_the_flag() {
    let g = autorun_guide();
    assert!(g.contains("\"no_save\": true"), "the guide never shows the flag");
    assert!(g.contains("shared draft"), "the guide never says when to set it");
    assert!(g.contains(SENTENCE.split(" POST").next().unwrap()), "the guide never quotes the failure");
    for w in SAVE_WORDS {
        assert!(g.contains(w), "the guide never names the save word {w}");
    }
}

// ---------------------------------------------------------------- the runner

fn quick() -> Timing {
    Timing { action_ms: 300, expect_ms: 300, nav_ms: 300, poll_ms: 20, highlight_ms: 0, lease_wait_ms: 300 }
}

#[tokio::test]
async fn a_no_save_case_switches_the_guard_on_before_anything_else() {
    let dir = tempfile::tempdir().unwrap();
    set_save_words(dir.path(), "acme", "PMS", &words(&["recalc"])).unwrap();
    let mut d = common::FakePage::default().driver();
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &no_save_script(one_click()), &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(d.methods()[..2], ["Network.setBypassServiceWorker".to_string(), "Fetch.enable".to_string()]);
    assert_eq!(rec.proposed, "Passed", "{rec:?}");
}

#[tokio::test]
async fn a_script_without_the_flag_is_never_intercepted() {
    let dir = tempfile::tempdir().unwrap();
    let mut script = no_save_script(one_click());
    script.no_save = false;
    let mut d = common::FakePage::default().driver();
    run_case(&mut d, dir.path(), "acme", "PMS", &script, &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert!(!d.methods().iter().any(|m| m.starts_with("Fetch.")), "{:?}", d.methods());
}

/// The typed patterns and the catch-all both refused: fail closed.
#[tokio::test]
async fn a_guard_that_cannot_start_blocks_the_case_before_step_1() {
    let _log = crate::serial::log_tail();
    let dir = tempfile::tempdir().unwrap();
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Fetch.enable" => Err(CdpError::Protocol { method: "Fetch.enable".into(), message: "not allowed".into() }),
        _ => page.answer(method, params),
    });
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &no_save_script(one_click()), &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(rec.proposed, "Blocked");
    assert!(rec.reason.starts_with("the no-save guard could not be set up: "), "{}", rec.reason);
    assert_eq!(
        d.methods(),
        vec!["Network.setBypassServiceWorker".to_string(), "Fetch.enable".to_string(), "Fetch.enable".to_string()],
        "nothing ran after the catch-all was refused too"
    );
    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    assert!(!lines.iter().any(|l| *l == format!("{TYPED_REFUSED}not allowed")), "said the types were refused: {lines:?}");
    assert!(rec.steps.iter().flat_map(|s| &s.outcomes).all(|o| o.detail.starts_with("not run:")));
}

/// A browser that refuses the typed patterns only: the case runs guarded
/// by the catch-all, and a save the page tries still fails it.
#[tokio::test]
async fn a_refused_request_type_falls_back_to_the_catch_all_and_the_case_runs_guarded() {
    let _log = crate::serial::log_tail();
    let dir = tempfile::tempdir().unwrap();
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Fetch.enable" if params["patterns"][0]["resourceType"].is_string() => Err(CdpError::Protocol {
            method: "Fetch.enable".into(),
            message: "Unknown resource type in fetch filter: 'Ping'".into(),
        }),
        _ => page.answer(method, params),
    });
    d.block_after = Some(("Input.dispatchMouseEvent".into(), SENTENCE.into()));
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &no_save_script(one_click()), &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    let enables: Vec<serde_json::Value> = d
        .calls
        .iter()
        .filter(|(m, _)| m == "Fetch.enable")
        .map(|(_, p)| p.clone())
        .collect();
    assert_eq!(enables, vec![fetch_enable_params(), fetch_enable_all_params()]);
    let m = d.methods();
    let click = m.iter().position(|x| x == "Input.dispatchMouseEvent").expect("the case never ran");
    assert_eq!(m[..click].iter().filter(|x| *x == "Fetch.enable").count(), 2, "{m:?}");
    assert_eq!(rec.proposed, "Failed", "{rec:?}");
    assert!(rec.reason.ends_with(SENTENCE), "{}", rec.reason);
}

#[tokio::test]
async fn a_blocked_save_fails_the_step_that_was_running_and_stops_the_case() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = common::FakePage::default().driver();
    // The block is noticed during the click's own calls.
    d.block_after = Some(("Input.dispatchMouseEvent".into(), SENTENCE.into()));
    let script = no_save_script(json!([
        { "step_number": 1, "actions": [
            { "kind": "click", "selector": "#save" },
            { "kind": "check_text", "value": "Saved" }
        ] },
        { "step_number": 2, "actions": [{ "kind": "check_text", "value": "Saved" }] }
    ]));
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &script, &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(rec.proposed, "Failed", "{rec:?}");
    assert_eq!(rec.reason, format!("step 1: {SENTENCE}"));
    let step1 = &rec.steps[0].outcomes;
    assert_eq!(step1[0].detail, SENTENCE);
    assert!(!step1[0].ok);
    assert!(step1[1].detail.starts_with("not run:"), "{}", step1[1].detail);
    assert!(rec.steps[1].outcomes[0].detail.starts_with("not run:"));
}

#[tokio::test]
async fn a_save_blocked_before_step_1_fails_the_case_without_running_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = common::FakePage::default().driver();
    // Noticed while the guard itself was being switched on: the page's own
    // load sent it.
    d.block_after = Some(("Fetch.enable".into(), SENTENCE.into()));
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &no_save_script(one_click()), &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(rec.proposed, "Failed", "{rec:?}");
    assert!(rec.reason.ends_with(SENTENCE), "{}", rec.reason);
    assert!(!d.methods().iter().any(|m| m == "Input.dispatchMouseEvent"), "the click ran: {:?}", d.methods());
}

#[tokio::test]
async fn a_browser_that_will_not_bypass_service_workers_blocks_the_case() {
    let dir = tempfile::tempdir().unwrap();
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Network.setBypassServiceWorker" => {
            Err(CdpError::Protocol { method: "Network.setBypassServiceWorker".into(), message: "not allowed".into() })
        }
        _ => page.answer(method, params),
    });
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &no_save_script(one_click()), &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(rec.proposed, "Blocked");
    assert!(rec.reason.starts_with("the no-save guard could not be set up: "), "{}", rec.reason);
    assert_eq!(d.methods(), vec!["Network.setBypassServiceWorker".to_string()], "anything ran after the refusal");
}

// ---------------------------------------------------------------- the supervised browser and the try

fn on_disk(dir: &std::path::Path, case_id: i32, no_save: bool) {
    let mut s = no_save_script(one_click());
    s.case_id = case_id;
    s.no_save = no_save;
    v2_lib::autorun::store::save_script(dir, &s).unwrap();
}

/// Minor (d): a step of a no-save case guards the browser; a step of a case
/// without the flag lifts the guard again.
#[tokio::test]
async fn the_guard_follows_the_case_whose_step_runs() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, true);
    on_disk(dir.path(), 8, false);
    set_save_words(dir.path(), "acme", "PMS", &words(&["recalc"])).unwrap();
    let mut d = common::FakePage::default().driver();
    let mut held = None;
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 7, true).await.unwrap();
    assert_eq!(held, Some(7));
    assert!(d.methods().contains(&"Fetch.enable".to_string()));
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 8, true).await.unwrap();
    assert_eq!(held, None);
    assert_eq!(d.methods().last().map(String::as_str), Some("Fetch.disable"));
}

#[tokio::test]
async fn a_case_with_no_script_on_this_machine_is_not_guarded() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = common::FakePage::default().driver();
    let mut held = None;
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 99, true).await.unwrap();
    assert!(!d.methods().iter().any(|m| m.starts_with("Fetch.")), "{:?}", d.methods());
}

#[tokio::test]
async fn a_supervised_guard_that_cannot_start_refuses_the_step() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, true);
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Fetch.enable" => Err(CdpError::Protocol { method: "Fetch.enable".into(), message: "not allowed".into() }),
        _ => page.answer(method, params),
    });
    let mut held = None;
    let why = guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 7, true).await.unwrap_err();
    assert!(why.starts_with("the no-save guard could not be set up: "), "{why}");
    assert_eq!(held, None);
}

/// Minor (c): a save stopped for one case and not yet reported is that
/// case's - written to the log under it - and never carried into the next.
#[tokio::test]
async fn a_stopped_save_is_not_carried_into_the_next_case() {
    let _log = crate::serial::log_tail();
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, true);
    on_disk(dir.path(), 8, true);
    let mut d = common::FakePage::default().driver();
    let mut held = None;
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 7, true).await.unwrap();
    d.save_blocked = Some(SENTENCE.to_string());
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 8, true).await.unwrap();
    assert_eq!(held, Some(8));
    assert_eq!(d.save_blocked, None, "case 7's save was carried into case 8");
    let lines: Vec<String> = v2_lib::applog::recent(400).into_iter().map(|l| l.message).collect();
    assert!(lines.iter().any(|l| l == &format!("Auto Test, case 7: {SENTENCE}")), "{lines:?}");
    // The same case asked again keeps what it has not reported yet.
    d.save_blocked = Some(SENTENCE.to_string());
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 8, true).await.unwrap();
    assert_eq!(d.save_blocked.as_deref(), Some(SENTENCE));
}

/// Minor (d): the try route's guard. A try for a no-save case runs in a
/// guarded browser, and a save the page tries fails it with the run's own
/// sentence.
#[tokio::test]
async fn a_try_for_a_no_save_case_is_guarded_and_fails_on_a_save() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, true);
    let mut d = common::FakePage::default().driver();
    d.block_after = Some(("Input.dispatchMouseEvent".into(), SENTENCE.into()));
    let mut held = None;
    let mut account = None;
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 7, false).await.unwrap();
    let click: v2_lib::browser::actions::Action =
        serde_json::from_value(json!({ "kind": "click", "selector": "#save" })).unwrap();
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "PMS", 1, &click).await;
    assert_eq!(status, 200);
    assert!(text.starts_with(&format!("failed: {SENTENCE}")), "{text}");
    let m = d.methods();
    let enabled = m.iter().position(|x| x == "Fetch.enable").expect("never guarded");
    let clicked = m.iter().position(|x| x == "Input.dispatchMouseEvent").expect("never clicked");
    assert!(enabled < clicked, "the click ran before the guard: {m:?}");
}

#[test]
fn a_try_must_name_its_case_as_a_number() {
    assert_eq!(try_case_id(r#"{ "action": {} }"#), Err((400, TRY_NEEDS_CASE.to_string())));
    assert_eq!(try_case_id(r#"{ "action": {}, "case_id": null }"#), Err((400, TRY_NEEDS_CASE.to_string())));
    assert_eq!(try_case_id(r#"{ "case_id": "7" }"#), Err((400, "case_id must be a number".to_string())));
    assert_eq!(try_case_id(r#"{ "case_id": 7.5 }"#), Err((400, "case_id must be a number".to_string())));
    assert_eq!(try_case_id(r#"{ "case_id": 7 }"#), Ok(7));
    assert_eq!(TRY_NEEDS_CASE, "name the case this try is for (case_id), so its no-save guard applies");
}

// ---------------------------------------------------------------- import

/// Imports `file` with its one click seen on the live app and case 7 read
/// from Azure DevOps, so the seen check lets it through.
fn import_seen(root: &std::path::Path, file: &std::path::Path) {
    let save = v2_lib::browser::locator::Target::from("#save");
    v2_lib::autorun::discovery_map::record_matched(root, "acme", "PMS", None, "/", &save, v2_lib::autorun::sessions::now_ms()).unwrap();
    let cases: v2_lib::commands::autorun::CaseTexts = [(7, vec![])].into_iter().collect();
    v2_lib::commands::autorun::import_scripts_from_path(root, "acme", "PMS", file.to_str().unwrap(), Some(&cases)).unwrap();
}

#[test]
fn an_import_keeps_must_not_save_on_a_script_that_has_it() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, true);
    let mut plain = no_save_script(one_click());
    plain.no_save = false;
    let file = dir.path().join("bundle.json");
    std::fs::write(&file, serde_json::to_string(&vec![plain]).unwrap()).unwrap();
    import_seen(dir.path(), &file);
    assert!(v2_lib::autorun::store::load_script(dir.path(), 7).unwrap().unwrap().no_save, "the import cleared it");
}

#[test]
fn an_import_can_turn_must_not_save_on() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 7, false);
    let file = dir.path().join("bundle.json");
    std::fs::write(&file, serde_json::to_string(&vec![no_save_script(one_click())]).unwrap()).unwrap();
    import_seen(dir.path(), &file);
    assert!(v2_lib::autorun::store::load_script(dir.path(), 7).unwrap().unwrap().no_save);
}

/// Review fix 2: a try adds a guard and never lifts one. While the person
/// supervises no-save case 5, a try that names unflagged case 6 - or a case
/// with no script at all - leaves the guard on, and a save it clicks is
/// still stopped with the sentence.
#[tokio::test]
async fn a_try_naming_another_case_never_lifts_the_guard() {
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 5, true);
    on_disk(dir.path(), 6, false);
    let mut d = common::FakePage::default().driver();
    let mut held = None;
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 5, true).await.unwrap();
    for named in [6, 99] {
        guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", named, false).await.unwrap();
        assert_eq!(held, Some(5), "case {named}'s try moved the guard");
    }
    use v2_lib::browser::cdp::Driver;
    assert!(d.is_guarding_saves(), "a try lifted the guard: {:?}", d.methods());
    assert!(!d.methods().iter().any(|m| m == "Fetch.disable"));

    d.block_after = Some(("Input.dispatchMouseEvent".into(), SENTENCE.into()));
    let click: v2_lib::browser::actions::Action =
        serde_json::from_value(json!({ "kind": "click", "selector": "#save" })).unwrap();
    let mut account = None;
    let mut lease = v2_lib::autorun::lease::Held::supervised();
    let (status, text) = try_in(&mut d, &mut account, &mut lease, dir.path(), "acme", "PMS", 1, &click).await;
    assert_eq!(status, 200);
    assert!(text.starts_with(&format!("failed: {SENTENCE}")), "{text}");

    // The person's own step of case 6 is what lifts it.
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 6, true).await.unwrap();
    assert_eq!(held, None);
    assert!(!d.is_guarding_saves());
}

/// Who owns the guard (`GuardOwner`): whoever armed it for their case, the
/// person's above the discovery's above a call's - a later call never takes
/// the person's or a discovery's - and nobody once it is off. Lifting it
/// (`lift_guard_of`) stops guarding and forgets its case and its owner; a
/// lift the browser refuses keeps both, so it is asked again.
#[tokio::test]
async fn the_guard_owner_follows_who_armed_it_and_a_lift_forgets_it() {
    use v2_lib::browser::cdp::Driver;
    use v2_lib::commands::autorun::{lift_guard_of, settle_guard_owner, GuardOwner};
    let dir = tempfile::tempdir().unwrap();
    on_disk(dir.path(), 5, true);
    on_disk(dir.path(), 6, true);
    let mut d = common::FakePage::default().driver();
    let (mut held, mut owner) = (None, None);
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 5, false).await.unwrap();
    settle_guard_owner(&d, held, &mut owner, 5, GuardOwner::Call { case_id: Some(5) });
    assert_eq!(owner, Some(GuardOwner::Call { case_id: Some(5) }));
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 6, false).await.unwrap();
    settle_guard_owner(&d, held, &mut owner, 6, GuardOwner::Call { case_id: Some(6) });
    assert_eq!(owner, Some(GuardOwner::Call { case_id: Some(6) }), "a later call's guard is that call's");
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 6, true).await.unwrap();
    settle_guard_owner(&d, held, &mut owner, 6, GuardOwner::Person);
    assert_eq!(owner, Some(GuardOwner::Person));
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 5, false).await.unwrap();
    settle_guard_owner(&d, held, &mut owner, 5, GuardOwner::Call { case_id: Some(5) });
    assert_eq!(owner, Some(GuardOwner::Person), "a call took the person's guard");
    // A case whose guard this is not leaves the owner as it is.
    settle_guard_owner(&d, held, &mut owner, 99, GuardOwner::Call { case_id: Some(99) });
    assert_eq!(owner, Some(GuardOwner::Person));

    assert!(lift_guard_of(&mut d, &mut held, &mut owner).await);
    assert!(!d.is_guarding_saves());
    assert_eq!((held, owner.clone()), (None, None));
    settle_guard_owner(&d, held, &mut owner, 5, GuardOwner::Person);
    assert_eq!(owner, None, "a guard that is off has no owner");

    // A lift the browser refuses keeps the guard's case and owner.
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Fetch.disable" => Err(CdpError::Protocol { method: "Fetch.disable".into(), message: "not now".into() }),
        _ => page.answer(method, params),
    });
    let (mut held, mut owner) = (None, Some(GuardOwner::Discovery));
    guard_for_case(&mut d, &mut held, dir.path(), "acme", "PMS", 5, false).await.unwrap();
    assert!(!lift_guard_of(&mut d, &mut held, &mut owner).await);
    assert_eq!((held, owner), (Some(5), Some(GuardOwner::Discovery)));
}

// ------------------------------------------- a sign-in's hold, judged honestly

fn navigated(loader: &str, url: &str) -> String {
    json!({ "method": "Page.frameNavigated", "params": { "frame": { "id": "F-main", "loaderId": loader, "url": url } } })
        .to_string()
}

fn sent_by(network_id: &str, loader: &str, url: &str) -> String {
    json!({ "method": "Network.requestWillBeSent", "params": {
        "requestId": network_id, "loaderId": loader, "timestamp": 1.0,
        "request": { "method": "POST", "url": url }
    } })
    .to_string()
}

fn paused_from(id: &str, url: &str, kind: &str, network_id: &str) -> String {
    json!({ "method": "Fetch.requestPaused", "params": {
        "requestId": id, "resourceType": kind, "networkId": network_id, "frameId": "F-main",
        "request": { "method": "POST", "url": url, "headers": {} }
    } })
    .to_string()
}

async fn read_waiting(cdp: &mut Cdp<FakeTransport>) {
    cdp.pump(Duration::from_millis(30)).await;
}

/// The draft page's pagehide beacon is paused before the sign-in asks for
/// the hold, but its pause is read after. It is judged as it was when the
/// browser paused it: refused. The hold takes effect only once the browser
/// has answered a command sent after it was asked for.
#[tokio::test]
async fn a_save_paused_before_the_hold_is_refused_even_when_read_after_it() {
    let mut cdp = guarded(&[]).await;
    // The sign-in page is the page on screen when the hold is asked for.
    cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
    read_waiting(&mut cdp).await;
    cdp.hold_saves(true);
    // Read with no command since the hold: still guarded. Its answer is id 3.
    cdp.transport_mut().incoming.push_back(paused("r0", "POST", "https://hr.example/api/SaveDraft"));
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r0").unwrap()["method"], "Fetch.failRequest");
    // Read ahead of the answer to the first command since the hold (id 4).
    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/api/SaveDraft?token=hunter2"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest", "the beacon was let through");
    assert!(cdp.take_save_blocked().is_some_and(|b| b.contains("POST /api/SaveDraft")));
    // From then on the hold is on: the sign-in's own requests go through.
    cdp.transport_mut().incoming.extend([
        sent_by("n2", "L-signin", "https://hr.example/api/Save"),
        paused_from("r2", "https://hr.example/api/Save", "XHR", "n2"),
    ]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.continueRequest");
    // Ending the hold takes effect at once.
    cdp.hold_saves(false);
    cdp.transport_mut().incoming.push_back(paused("r3", "POST", "https://hr.example/api/Save"));
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r3").unwrap()["method"], "Fetch.failRequest");
}

/// A guarded client that has left the draft (loader L-draft) for the
/// sign-in page (L-signin), and whose sign-in hold has taken effect. Its
/// next frame is id 4.
async fn signing_in() -> Cdp<FakeTransport> {
    let mut cdp = guarded(&["login"]).await;
    cdp.transport_mut().incoming.extend([
        navigated("L-draft", "https://hr.example/draft"),
        navigated("L-signin", "https://hr.example/login"),
    ]);
    read_waiting(&mut cdp).await;
    cdp.hold_saves(true);
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    cdp
}

/// The page being left sends its beacon late: it is paused only after the
/// hold took effect. A ping is still stopped.
#[tokio::test]
async fn a_ping_paused_after_the_hold_took_effect_is_still_refused() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.push_back(paused_from("r1", "https://hr.example/api/SaveDraft", "Ping", "n1"));
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
    assert!(cdp.take_save_blocked().is_some_and(|b| b.contains("POST /api/SaveDraft")));
}

/// A save from the document left before the hold, paused after it took
/// effect, is still stopped - here its document is learnt only after its
/// pause is read.
#[tokio::test]
async fn a_save_from_the_page_being_left_paused_after_the_hold_is_still_refused() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.push_back(paused_from("r1", "https://hr.example/api/SaveDraft", "Fetch", "n1"));
    read_waiting(&mut cdp).await;
    assert!(answer_to(&cdp, "r1").is_none(), "answered before its document was known");
    cdp.transport_mut().incoming.push_back(sent_by("n1", "L-draft", "https://hr.example/api/SaveDraft"));
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
    assert!(cdp.take_save_blocked().is_some_and(|b| b.contains("POST /api/SaveDraft")));
}

/// The sign-in page's own login goes through: sent by the page the sign-in
/// arrived on, or as the navigation that page's form starts.
#[tokio::test]
async fn the_sign_in_pages_own_login_goes_through() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.extend([
        sent_by("n1", "L-signin", "https://hr.example/api/login"),
        paused_from("r1", "https://hr.example/api/login", "XHR", "n1"),
        paused_from("r2", "https://hr.example/Account/login", "Document", "n2"),
        sent_by("n2", "L-next", "https://hr.example/Account/login"),
    ]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);
}

/// A sign-in page's form post is a navigation, a new document by
/// definition, so it goes through even when the browser does not say which
/// document sent it (no Network domain). Any other save it cannot place is
/// stopped.
#[tokio::test]
async fn a_sign_in_form_post_goes_through_even_unplaced() {
    let mut cdp = signing_in().await;
    let unplaced = |id: &str, kind: &str| {
        json!({ "method": "Fetch.requestPaused", "params": {
            "requestId": id, "resourceType": kind, "frameId": "F-main",
            "request": { "method": "POST", "url": "https://hr.example/Account/login", "headers": {} }
        } })
        .to_string()
    };
    cdp.transport_mut().incoming.extend([unplaced("r1", "Document"), unplaced("r2", "XHR")]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.failRequest");
}

// ------------------------------- during a hold, only the sign-in's documents

/// A save from a document never seen at all is not the sign-in's: refused.
#[tokio::test]
async fn a_save_from_a_document_never_seen_is_refused() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.extend([
        sent_by("n1", "L-unknown", "https://hr.example/api/Save"),
        paused_from("r1", "https://hr.example/api/Save", "XHR", "n1"),
    ]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
}

/// The sign-in page announced a little late - after the hold was asked
/// for - is first seen after it, so its login goes through; the draft's
/// save does not.
#[tokio::test]
async fn a_sign_in_page_announced_late_still_logs_in() {
    for after_effect in [false, true] {
        let mut cdp = guarded(&["login"]).await;
        cdp.transport_mut().incoming.push_back(navigated("L-draft", "https://hr.example/draft"));
        read_waiting(&mut cdp).await;
        cdp.hold_saves(true);
        if !after_effect {
            cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
        }
        cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
        cdp.call("Runtime.evaluate", json!({})).await.unwrap();
        if after_effect {
            cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
        }
        cdp.transport_mut().incoming.extend([
            sent_by("n1", "L-signin", "https://hr.example/api/login"),
            paused_from("r1", "https://hr.example/api/login", "XHR", "n1"),
            sent_by("n2", "L-draft", "https://hr.example/api/SaveDraft"),
            paused_from("r2", "https://hr.example/api/SaveDraft", "XHR", "n2"),
        ]);
        read_waiting(&mut cdp).await;
        assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest", "after effect: {after_effect}");
        assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.failRequest", "after effect: {after_effect}");
    }
}

/// Only a TOP-LEVEL navigation counts as a new document: a frame's
/// navigation from a document older than the hold is refused.
#[tokio::test]
async fn a_frames_navigation_from_before_the_hold_is_refused() {
    let mut cdp = signing_in().await;
    let mut frame_nav: serde_json::Value =
        serde_json::from_str(&paused_from("r1", "https://hr.example/api/SaveDraft", "Document", "n1")).unwrap();
    frame_nav["params"]["frameId"] = json!("F-child");
    cdp.transport_mut().incoming.extend([sent_by("n1", "L-draft", "https://hr.example/api/SaveDraft"), frame_nav.to_string()]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
}

/// A same-document navigation (only the fragment changes) is no new
/// document: the sign-in page stays the one allowed, the draft stays not.
#[tokio::test]
async fn a_same_document_navigation_keeps_the_allowed_document() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.extend([
        json!({ "method": "Page.navigatedWithinDocument", "params": { "frameId": "F-main", "url": "https://hr.example/login#step2" } })
            .to_string(),
        sent_by("n1", "L-signin", "https://hr.example/api/login"),
        paused_from("r1", "https://hr.example/api/login", "XHR", "n1"),
        sent_by("n2", "L-draft", "https://hr.example/api/SaveDraft"),
        paused_from("r2", "https://hr.example/api/SaveDraft", "XHR", "n2"),
    ]);
    read_waiting(&mut cdp).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.failRequest");
}

/// A save whose document never becomes known is refused at `PARK_LIMIT`.
#[tokio::test]
async fn a_parked_save_is_refused_at_its_limit() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.push_back(paused_from("r1", "https://hr.example/api/Save", "XHR", "n9"));
    read_waiting(&mut cdp).await;
    assert!(answer_to(&cdp, "r1").is_none());
    cdp.pump(Duration::from_millis(2500)).await;
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
}

/// A command whose answer waits on a parked save (the page will not answer
/// until its request is) returns at the save's limit, with the save
/// refused - never at the call's own timeout. The browser never says the
/// save's document (no Network events).
#[tokio::test]
async fn a_command_waiting_on_a_parked_save_returns_at_its_limit() {
    let mut cdp = signing_in().await;
    cdp.transport_mut().incoming.push_back(paused_from("r1", "https://hr.example/api/Save", "XHR", "n9"));
    read_waiting(&mut cdp).await;
    // The call is id 4; its answer comes once the save has been answered.
    cdp.transport_mut().release_on = Some(("Fetch.failRequest", r#"{"id":4,"result":{"done":true}}"#.to_string()));
    let started = std::time::Instant::now();
    let got = cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    let took = started.elapsed();
    assert_eq!(got["done"], true);
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
    assert!(took < Duration::from_secs(4), "the command waited {took:?}");
}

/// A step's picture is no longer waited for, so it no longer reads what
/// the page sent after the step's last action. The cheap call made in its
/// place does: a save the page sent then still fails that step's last
/// outcome, read at the same point as before.
#[tokio::test]
async fn a_save_sent_after_the_last_action_fails_it_while_the_picture_is_still_taken() {
    let dir = tempfile::tempdir().unwrap();
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| match method {
        "Page.captureScreenshot" => Ok(json!({ "data": "/9j/4AAQ" })),
        _ => page.answer(method, params),
    });
    d.defers = true;
    d.block_after = Some((v2_lib::autorun::runner::READ_WHAT_THE_PAGE_SENT.into(), SENTENCE.into()));
    let script = no_save_script(json!([
        { "step_number": 1, "actions": [{ "kind": "click", "selector": "#save" }] },
        { "step_number": 2, "actions": [{ "kind": "click", "selector": "#next" }] }
    ]));
    let rec = run_case(&mut d, dir.path(), "acme", "PMS", &script, &quick(), &AtomicBool::new(false), &mut |_| {}).await;
    let one = rec.steps.iter().find(|s| s.step_number == 1).expect("step 1 was not recorded");
    assert_eq!(one.outcomes.last().map(|o| o.detail.as_str()), Some(SENTENCE), "{rec:?}");
    assert!(one.screenshot.is_some(), "the step's picture was lost: {rec:?}");
    let two = rec.steps.iter().find(|s| s.step_number == 2).expect("step 2 was not recorded");
    assert!(two.outcomes.iter().all(|o| o.detail.starts_with("not run:")), "{rec:?}");
    assert_eq!(rec.proposed, "Failed", "{rec:?}");
}

// ------------------------------------------------- the save-click window

fn named(name: &str) -> Target {
    Target::One(LocatorStep { name: Some(name.to_string()), role: Some("button".to_string()), ..Default::default() })
}
fn texted(text: &str) -> Target {
    Target::One(LocatorStep { text: Some(text.to_string()), ..Default::default() })
}
fn styled(css: &str) -> Target {
    Target::One(LocatorStep { css: Some(css.to_string()), ..Default::default() })
}

#[test]
fn click_saves_on_save_and_continue_button() {
    assert!(click_saves(&named("Save & Continue"), &[]));
    assert!(click_saves(&texted("Submit"), &[]));
    assert!(click_saves(&named("Continue"), &[]));
}

#[test]
fn click_saves_on_css_id() {
    assert!(click_saves(&styled("#btnSaveContinue"), &[]));
    assert!(click_saves(&styled(".btn-add-row"), &[]));
}

#[test]
fn click_saves_false_for_search_next_and_address() {
    for t in [named("Search"), named("Address book"), styled("#padding")] {
        assert!(!click_saves(&t, &[]), "{t:?}");
    }
}

#[test]
fn click_saves_project_word() {
    assert!(click_saves(&named("Archive"), &words(&["archive"])));
    assert!(!click_saves(&named("Archive"), &[]));
}

#[test]
fn click_saves_on_every_committing_button() {
    for n in [
        "Save", "Submit", "Continue", "Save & Continue", "Finish", "Done", "Complete", "Apply", "Confirm", "Approve",
        "Reject", "Publish", "Update", "Create", "Add", "Delete", "Remove", "Send", "Next", "OK", "Yes",
    ] {
        assert!(click_saves(&named(n), &[]), "{n}");
    }
    for n in ["Search", "Cancel", "Facebook", "Book a room", "Back"] {
        assert!(!click_saves(&named(n), &[]), "{n}");
    }
}

#[test]
fn element_saves_reads_what_the_clicked_element_says() {
    let t = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(element_saves(&t(&["", "", "Finish", ""]), &[]));
    assert!(element_saves(&t(&["Save"]), &[]));
    assert!(!element_saves(&t(&["Search", "", "Look up", ""]), &[]));
}

#[test]
fn enter_and_space_submit() {
    for k in ["Enter", "Shift+Enter", "Space", "NumpadEnter", "Control+Enter"] {
        assert!(key_submits(k), "{k}");
    }
    for k in ["Tab", "Escape", "ArrowDown", "a", ""] {
        assert!(!key_submits(k), "{k}");
    }
}

#[test]
fn verdict_blocks_any_write_in_save_click_window() {
    assert!(verdict("POST", "https://x/hr/PMSV10/wizard", &[], true));
    assert!(!verdict("POST", "https://x/hr/PMSV10/wizard", &[], false));
}

#[test]
fn verdict_lets_reads_through_in_the_window() {
    assert!(!verdict("GET", "https://x/hr/PMSV10/wizard", &[], true));
    assert!(!verdict("HEAD", "https://x/hr/PMSV10/wizard", &[], true));
}

#[test]
fn let_through_line_names_method_and_path_only() {
    let line = let_through_line(&[("POST".to_string(), "/hr/PMSV10/wizard".to_string())]).unwrap();
    assert!(line.contains("POST /hr/PMSV10/wizard"), "{line}");
    assert!(!line.contains("http") && !line.contains('?'), "{line}");
    assert_eq!(let_through_line(&[]), None);
}

#[tokio::test]
async fn wizard_post_after_save_click_is_stopped() {
    let mut cdp = guarded(&[]).await;
    // No window: a wizard post has no save word and goes through.
    cdp.transport_mut().incoming.extend([
        paused("r0", "POST", "https://hr.example/hr/PMSV10/wizard?x=1"),
        r#"{"id":3,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r0").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);

    cdp.open_save_click_window();
    // r0's answer took id 4, so this call is 5. A read goes through, the
    // write is failed.
    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/hr/PMSV10/wizard?x=1"),
        paused("r2", "GET", "https://hr.example/hr/PMSV10/wizard"),
        r#"{"id":5,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.failRequest");
    assert_eq!(answer_to(&cdp, "r2").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(
        cdp.take_save_blocked().as_deref(),
        Some("this script must not save, but the page tried to send POST /hr/PMSV10/wizard - it was stopped before it reached the server")
    );
}

#[tokio::test]
async fn sign_in_posts_are_never_stopped() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
    read_waiting(&mut cdp).await;
    cdp.hold_saves(true);
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    cdp.open_save_click_window();
    cdp.transport_mut().incoming.extend([
        sent_by("n1", "L-signin", "https://hr.example/Account/Login"),
        paused_from("r1", "https://hr.example/Account/Login", "XHR", "n1"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);
}

#[tokio::test]
async fn a_window_never_outlives_a_hold() {
    let mut cdp = guarded(&[]).await;
    cdp.transport_mut().incoming.push_back(navigated("L-signin", "https://hr.example/login"));
    read_waiting(&mut cdp).await;
    cdp.open_save_click_window();
    cdp.hold_saves(true);
    cdp.transport_mut().incoming.push_back(r#"{"id":3,"result":{}}"#.to_string());
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    // Asked for during the hold: no window.
    cdp.open_save_click_window();
    cdp.hold_saves(false);
    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/Home/Load"),
        r#"{"id":4,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
    assert_eq!(cdp.take_save_blocked(), None);
}

#[tokio::test]
async fn a_closed_window_lets_writes_through_again() {
    let mut cdp = guarded(&[]).await;
    cdp.open_save_click_window();
    cdp.close_save_click_window();
    cdp.transport_mut().incoming.extend([
        paused("r1", "POST", "https://hr.example/hr/PMSV10/wizard"),
        r#"{"id":3,"result":{}}"#.to_string(),
    ]);
    cdp.call("Runtime.evaluate", json!({})).await.unwrap();
    assert_eq!(answer_to(&cdp, "r1").unwrap()["method"], "Fetch.continueRequest");
}

fn click_action(selector: &str) -> v2_lib::browser::actions::Action {
    serde_json::from_value(json!({ "kind": "click", "selector": selector })).unwrap()
}

/// A click on a save-named control on a guarded driver opens the window;
/// on an unguarded driver, on a search control, or as the runner's own
/// action, it does not.
#[tokio::test]
async fn a_click_opens_the_window_only_for_a_save_named_control_on_a_guard() {
    use v2_lib::browser::actions::{execute_in, Policy};
    use v2_lib::browser::cdp::Driver as _;
    let timing = quick();
    for (guard, selector, runner, windows) in
        [(true, "#save", false, 1), (true, "#search", false, 0), (false, "#save", false, 0), (true, "#save", true, 0)]
    {
        let page = common::FakePage::default();
        let mut d = common::ScriptedDriver::new(move |method, params| page.answer(method, params));
        if guard {
            d.call("Fetch.enable", json!({})).await.unwrap();
        }
        let policy = if runner { Policy::open().as_runner() } else { Policy::open() };
        execute_in(&mut d, &click_action(selector), &timing, &policy).await;
        assert_eq!(d.save_windows, windows, "guard {guard} {selector} runner {runner}");
    }
}

#[tokio::test]
async fn enter_opens_the_window_on_a_guard() {
    use v2_lib::browser::actions::{execute_in, Policy};
    use v2_lib::browser::cdp::Driver as _;
    let page = common::FakePage::default();
    let mut d = common::ScriptedDriver::new(move |method, params| page.answer(method, params));
    d.call("Fetch.enable", json!({})).await.unwrap();
    let a: v2_lib::browser::actions::Action = serde_json::from_value(json!({ "kind": "press_key", "key": "Enter" })).unwrap();
    execute_in(&mut d, &a, &quick(), &Policy::open()).await;
    assert_eq!(d.save_windows, 1);
}

/// A POST that reads (a list, a lookup, a log) is not a refusal's write; one
/// with a save word of its own is a save whatever else it says.
#[test]
fn a_post_to_a_read_shaped_path_looks_like_a_read() {
    use v2_lib::browser::save_guard::looks_like_read;
    for path in [
        "/api/GetList", "/hr/lookup/employees", "/x/Search?q=1", "/api/AutoComplete", "/api/Suggest", "/api/log", "/api/Track",
        "/api/telemetry", "/ping", "/api/heartbeat", "/hr/AutoSave", "/api/FilterEmployees", "/api/LoadGrid", "/api/QueryRows",
        "/api/employee_find", "/api/Logs",
    ] {
        assert!(looks_like_read("POST", path), "{path}");
    }
    for path in ["/api/SaveSearch", "/api/eval-rules", "/hr/login", "/hr/catalog/update", "/api/Submit", "/api/Budget", "/api/CreateList"] {
        assert!(!looks_like_read("POST", path), "{path}");
    }
    // Only a writing method can be a write in disguise.
    assert!(!looks_like_read("GET", "/api/GetList"));
}
