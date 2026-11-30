//! The step observer: what a page showed during a step, kept for
//! `expect_text_seen` and `expect_no_message` to judge after it is gone.
//!
//! The browser is a scripted fake: it answers the observer's read with the
//! `Seen` values a test scripts, in turn, and logs every arm and read so a
//! test can say where in a step they happened. The script itself
//! (`step_observer.js`) is run against jsdom in `tests/lib/stepObserver.test.ts`.

use crate::common::{quick, FakePage, ScriptedDriver};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use v2_lib::autorun::runner::run_step;
use v2_lib::autorun::StepScript;
use v2_lib::browser::actions::{Action, ActionOutcome};
use v2_lib::browser::cdp::Driver;
use v2_lib::browser::step_observer::{
    merge, Seen, BINDING, MAX_NO_MESSAGE_MS, MAX_SEEN, MAX_SEEN_CHARS, OBSERVER_JS, READ_JS, STOP_JS,
};

fn action(v: Value) -> Action {
    serde_json::from_value(v).unwrap()
}

fn step(actions: Vec<Action>) -> StepScript {
    StepScript { step_number: 1, actions, unchecked: None, cleanup: false, because: Vec::new(), by_auto_run: false }
}

/// What the fake page answers, and what it was asked.
#[derive(Default)]
struct Script {
    /// The observer's reads, in turn; nothing once they run out.
    reads: VecDeque<Value>,
    /// Every arm (`a`) and read (`r`), in order.
    log: String,
    /// What the page's own message read (`page_messages`) answers, in turn.
    messages: VecDeque<Vec<&'static str>>,
    /// Whether the page shows the text now (`ON_PAGE_NOW_JS`).
    on_page: bool,
    /// What an element reads, for a check that names a selector.
    texts: Vec<&'static str>,
}

type Shared = Arc<Mutex<Script>>;

fn seen(texts: &[&str], messages: &[&str]) -> Value {
    json!({ "texts": texts, "messages": messages, "truncated": false })
}

fn browser(script: Script) -> (ScriptedDriver, Shared) {
    let shared: Shared = Arc::new(Mutex::new(script));
    let inner = shared.clone();
    let page = if shared.lock().unwrap().texts.is_empty() {
        FakePage::default()
    } else {
        FakePage { texts: shared.lock().unwrap().texts.clone(), ..FakePage::default() }
    };
    let d = ScriptedDriver::new(move |method, params| {
        let mut s = inner.lock().unwrap();
        match method {
            "Page.addScriptToEvaluateOnNewDocument" => Ok(json!({ "identifier": "S1" })),
            "Runtime.evaluate" if params["expression"] == OBSERVER_JS => {
                s.log.push('a');
                Ok(json!({ "result": { "value": true } }))
            }
            "Runtime.evaluate" if params["expression"] == READ_JS => {
                s.log.push('r');
                let v = s.reads.pop_front().unwrap_or_else(|| seen(&[], &[]));
                Ok(json!({ "result": { "value": v } }))
            }
            "Runtime.evaluate" if params["expression"] == v2_lib::browser::page_messages::READ_JS => {
                let said = s.messages.pop_front().unwrap_or_default();
                let messages: Vec<Value> = said.iter().map(|t| json!({ "text": t, "where": "page" })).collect();
                Ok(json!({ "result": { "value": { "messages": messages, "step": null, "path": "/p" } } }))
            }
            "Runtime.callFunctionOn" if params["functionDeclaration"] == v2_lib::browser::step_observer::ON_PAGE_NOW_JS => {
                Ok(json!({ "result": { "value": s.on_page } }))
            }
            "Page.navigate" => Ok(json!({ "frameId": "F", "loaderId": "L" })),
            _ => page.answer(method, params),
        }
    });
    (d, shared)
}

fn navigates(d: &mut ScriptedDriver) {
    d.on_call_events.push((
        "Page.navigate".into(),
        v2_lib::browser::cdp::Event {
            method: "Page.lifecycleEvent".into(),
            params: json!({ "frameId": "F", "loaderId": "L", "name": "load" }),
        },
    ));
}

async fn run(d: &mut ScriptedDriver, actions: Vec<Action>) -> Vec<ActionOutcome> {
    let dir = tempfile::tempdir().unwrap();
    let mut acc: Option<String> = None;
    run_step(d, dir.path(), "Acme", "Web", &step(actions), &quick(), &mut acc).await.unwrap()
}

fn click() -> Action {
    action(json!({ "kind": "click", "selector": { "css": "#save" } }))
}

fn text_seen(value: &str, contains: bool) -> Action {
    action(json!({ "kind": "expect_text_seen", "value": value, "contains": contains }))
}

// ----------------------------------------------------------- expect_text_seen

#[tokio::test]
async fn text_seen_passes_when_seen_then_gone() {
    // The toast came while the click ran, and had faded by the time the
    // check looked: the page now shows nothing, on the page or in the record.
    let (mut d, shared) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&["Saved successfully"], &[]), seen(&[], &[])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), text_seen("Saved successfully", false)]).await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert!(out[1].ok, "{:?}", out[1]);
    assert_eq!(out[1].detail, "\"Saved successfully\" was seen during the step");
    // Armed and emptied before the first action, then read and armed again
    // after the click.
    assert!(shared.lock().unwrap().log.starts_with("arra"), "{}", shared.lock().unwrap().log);
}

#[tokio::test]
async fn text_seen_contains() {
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&["Employee Saved successfully."], &[])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), text_seen("Saved successfully", true)]).await;
    assert!(out[1].ok, "{:?}", out[1]);

    // Without `contains` a part of a text is not the text.
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&["Employee Saved successfully."], &[])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), text_seen("Saved successfully", false)]).await;
    assert!(!out[1].ok, "{:?}", out[1]);
}

fn flushed(texts: &[&str]) -> v2_lib::browser::cdp::Event {
    v2_lib::browser::cdp::Event {
        method: "Runtime.bindingCalled".into(),
        params: json!({ "name": BINDING, "payload": seen(texts, &[]).to_string() }),
    }
}

#[tokio::test]
async fn a_click_that_loads_a_new_document_keeps_the_old_tail_and_the_new_head() {
    // The old document flushed what it showed on its way out; the new one,
    // seeded with the observer, holds what its scripts added first.
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&["Welcome to step 2"], &[])]),
        ..Script::default()
    });
    d.on_call_events.push(("Input.dispatchMouseEvent".into(), flushed(&["Saving & Continuing..."])));
    let out = run(&mut d, vec![click(), text_seen("Saving & Continuing...", false), text_seen("Welcome to step 2", false)]).await;
    assert!(out.iter().all(|o| o.ok), "{out:?}");
}

#[tokio::test]
async fn the_watch_seeds_new_documents_and_is_taken_away_when_the_step_passes() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    run(&mut d, vec![text_seen("x", true)]).await;
    assert_eq!(d.calls_to("Runtime.addBinding"), vec![json!({ "name": BINDING })]);
    assert_eq!(d.calls_to("Page.addScriptToEvaluateOnNewDocument"), vec![json!({ "source": OBSERVER_JS })]);
    assert_eq!(d.calls_to("Page.removeScriptToEvaluateOnNewDocument"), vec![json!({ "identifier": "S1" })]);
    assert_eq!(d.calls_to("Runtime.removeBinding"), vec![json!({ "name": BINDING })]);
    // The page's observers are disconnected, and nothing is read after that.
    let last = d.calls_to("Runtime.evaluate").pop().unwrap();
    assert_eq!(last["expression"], STOP_JS);
}

#[tokio::test]
async fn the_watch_is_taken_away_when_the_step_fails() {
    let (mut d, _) = browser(Script::default());
    let out = run(&mut d, vec![click(), text_seen("never shown", false), click()]).await;
    assert!(!out[1].ok && !out[2].ok, "{out:?}");
    assert_eq!(d.calls_to("Page.removeScriptToEvaluateOnNewDocument"), vec![json!({ "identifier": "S1" })]);
    assert_eq!(d.calls_to("Runtime.removeBinding").len(), 1);
    assert_eq!(d.calls_to("Runtime.evaluate").pop().unwrap()["expression"], STOP_JS);
}

#[tokio::test]
async fn a_flush_that_nobody_was_waiting_for_is_dropped_at_the_end() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    d.events.push_back(flushed(&["late"]));
    run(&mut d, vec![text_seen("x", true)]).await;
    assert!(d.events.iter().all(|e| e.method != "Runtime.bindingCalled"), "{:?}", d.events);
}

#[tokio::test]
async fn a_flush_left_by_an_earlier_step_is_not_this_steps() {
    // The earlier step's tail is still queued when this one begins.
    let (mut d, _) = browser(Script::default());
    d.events.push_back(flushed(&["Earlier step's toast"]));
    let out = run(&mut d, vec![text_seen("Earlier step's toast", false)]).await;
    assert!(!out[0].ok, "{:?}", out[0]);
}

#[tokio::test]
async fn a_page_that_flushes_without_end_does_not_hold_the_step() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    for i in 0..1000 {
        d.events.push_back(flushed(&[&format!("spam {i}")]));
    }
    d.on_call_events.push(("Input.dispatchMouseEvent".into(), flushed(&["from the click"])));
    let out = run(&mut d, vec![click(), text_seen("x", true)]).await;
    assert!(out[0].ok && out[1].ok, "{out:?}");
}

#[tokio::test]
async fn a_watched_step_that_switches_tabs_leaves_nothing_armed_on_the_first() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    d.tabs.open.push("second".to_string());
    let out = run(
        &mut d,
        vec![action(json!({ "kind": "switch_tab", "name": "second" })), click(), text_seen("x", true)],
    )
    .await;
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    let on = |tab: &str, method: &str| d.tabs.calls.iter().filter(|(t, m)| t == tab && m == method).count();
    // Armed in each tab it was in, and taken away from each, where it was.
    for tab in ["main", "second"] {
        assert_eq!(on(tab, "Page.addScriptToEvaluateOnNewDocument"), 1, "{tab}: {:?}", d.tabs.calls);
        assert_eq!(on(tab, "Page.removeScriptToEvaluateOnNewDocument"), 1, "{tab}");
        assert_eq!(on(tab, "Runtime.removeBinding"), 1, "{tab}");
    }
    // The first tab was stopped (its observers disconnected) before the step ended in the second.
    let stops = d
        .calls
        .iter()
        .zip(d.tabs.calls.iter())
        .filter(|((m, p), (_, _))| m == "Runtime.evaluate" && p["expression"] == STOP_JS)
        .map(|(_, (tab, _))| tab.clone())
        .collect::<Vec<_>>();
    assert_eq!(stops.len(), 2, "{stops:?}");
    assert!(stops.contains(&"main".to_string()) && stops.contains(&"second".to_string()), "{stops:?}");
    // The step ends in the tab it was in.
    assert_eq!(d.tabs.now(), "second");
}

#[tokio::test]
async fn a_watched_step_whose_current_tab_closed_itself_leaves_that_as_it_was() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    d.tabs.open.push("popup".to_string());
    d.tabs.closes_on = Some(("Input.dispatchMouseEvent".to_string(), "popup".to_string()));
    run(&mut d, vec![action(json!({ "kind": "switch_tab", "name": "popup" })), click(), text_seen("x", true)]).await;
    // The next step still finds the tab gone, and is still in it.
    assert_eq!(d.missing_tab(), Some("popup".to_string()));
    assert_eq!(d.tabs.now(), "popup");
    assert_eq!(d.tabs.current, "popup");
}

#[tokio::test]
async fn text_seen_names_an_element_for_the_page_now() {
    // Seen nothing, but the named element reads that text now.
    let (mut d, _) = browser(Script { texts: vec!["Saved"], ..Script::default() });
    let ok = run(&mut d, vec![action(json!({ "kind": "expect_text_seen", "value": "Saved", "selector": { "css": "#toast" } }))]).await;
    assert!(ok[0].ok, "{:?}", ok[0]);
    assert_eq!(ok[0].detail, "\"Saved\" is on the page");
    let (mut d, _) = browser(Script { texts: vec!["Saved"], ..Script::default() });
    let no = run(&mut d, vec![action(json!({ "kind": "expect_text_seen", "value": "Other", "selector": { "css": "#toast" } }))]).await;
    assert!(!no[0].ok, "{:?}", no[0]);
}

#[tokio::test]
async fn text_seen_passes_for_text_on_the_page_now() {
    let (mut d, _) = browser(Script { on_page: true, ..Script::default() });
    let out = run(&mut d, vec![text_seen("Welcome", true)]).await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert_eq!(out[0].detail, "\"Welcome\" is on the page");
}

#[tokio::test]
async fn text_seen_fails_with_sentence() {
    let (mut d, _) = browser(Script { reads: VecDeque::from([seen(&["Something else"], &[])]), ..Script::default() });
    let out = run(&mut d, vec![click(), text_seen("Saved successfully", false)]).await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert!(!out[1].ok, "{:?}", out[1]);
    assert!(out[1].detail.starts_with("\"Saved successfully\" was not seen during the step"), "{}", out[1].detail);
}

#[tokio::test]
async fn text_seen_names_a_record_that_was_cut() {
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), json!({ "texts": ["a"], "messages": [], "truncated": true })]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), text_seen("Saved", false)]).await;
    assert!(!out[1].ok);
    assert!(out[1].detail.contains("more text than is kept"), "{}", out[1].detail);
}

#[tokio::test]
async fn observer_record_survives_new_document() {
    // Reload replaces the document and the observer with it: what the old
    // one held is read first, and the new one is armed after.
    let (mut d, shared) = browser(Script {
        reads: VecDeque::from([
            seen(&[], &[]),
            seen(&["Saving the form"], &[]),
            seen(&[], &[]),
            seen(&["Done"], &[]),
        ]),
        ..Script::default()
    });
    navigates(&mut d);
    let out = run(
        &mut d,
        vec![action(json!({ "kind": "navigate", "url": "https://hr.example/next" })), text_seen("Saving the form", false)],
    )
    .await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert!(out[1].ok, "{:?}", out[1]);
    // begin: arm, read; before the navigation: read, arm; after it: read, arm;
    // the check: read, arm.
    assert_eq!(shared.lock().unwrap().log, "arrarara", "{}", shared.lock().unwrap().log);
}

// ---------------------------------------------------------- expect_no_message

fn no_message(within_ms: u32) -> Action {
    action(json!({ "kind": "expect_no_message", "within_ms": within_ms }))
}

#[tokio::test]
async fn no_message_fails_on_vanished_toast() {
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&["Saved successfully"], &["Saved successfully"])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), no_message(50)]).await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert!(!out[1].ok, "{:?}", out[1]);
    assert!(out[1].detail.starts_with("a message appeared: \"Saved successfully\""), "{}", out[1].detail);
}

#[tokio::test]
async fn no_message_passes_when_quiet() {
    let (mut d, _) = browser(Script::default());
    let out = run(&mut d, vec![click(), no_message(30)]).await;
    assert!(out[0].ok && out[1].ok, "{out:?}");
}

#[tokio::test]
async fn no_message_names_what_an_action_reported() {
    // The observer saw nothing; the click's own before-and-after read found a
    // message the page now shows, which is the step's too.
    // The first read is the step's baseline, then the click's before and after.
    let (mut d, _) = browser(Script {
        messages: VecDeque::from([vec![], vec![], vec!["Weightage must total 100."]]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), no_message(30)]).await;
    assert!(!out[1].ok, "{:?}", out[1]);
    assert!(out[1].detail.contains("Weightage must total 100."), "{}", out[1].detail);
}

#[tokio::test]
async fn no_message_shows_a_redacted_message_cut_to_300_characters() {
    let long = format!("Token abcdefghijklmnopqrstuvwxyz0123456789 {}", "x".repeat(400));
    let (mut d, _) = browser(Script { reads: VecDeque::from([seen(&[], &[]), seen(&[], &[&long])]), ..Script::default() });
    let out = run(&mut d, vec![click(), no_message(30)]).await;
    let said = out[1].detail.strip_prefix("a message appeared: \"").and_then(|d| d.split("\"").next()).unwrap_or("");
    assert!(!out[1].ok);
    assert!(said.chars().count() <= 300, "{}", said.chars().count());
}

#[tokio::test]
async fn no_message_sees_one_that_appears_within_the_wait() {
    // Nothing at first; the page shows a message on a later look.
    let (mut d, _) = browser(Script {
        reads: VecDeque::from([seen(&[], &[]), seen(&[], &[]), seen(&[], &[]), seen(&[], &["Session expiring"])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![no_message(200)]).await;
    assert!(!out[0].ok, "{:?}", out[0]);
    assert!(out[0].detail.contains("Session expiring"), "{}", out[0].detail);
}

#[tokio::test]
async fn no_message_fails_on_a_message_shown_by_a_style_change_alone() {
    // No node was added, so the observer has nothing; the page's own read,
    // against what it showed when the step began, finds the message.
    let (mut d, _) = browser(Script {
        messages: VecDeque::from([vec![], vec![], vec![], vec!["Session expiring"]]),
        ..Script::default()
    });
    let out = run(&mut d, vec![no_message(200)]).await;
    assert!(!out[0].ok, "{:?}", out[0]);
    assert!(out[0].detail.starts_with("a message appeared: \"Session expiring\""), "{}", out[0].detail);
}

#[tokio::test]
async fn no_message_ignores_a_message_the_page_showed_before_the_step() {
    let (mut d, _) = browser(Script {
        messages: VecDeque::from([vec!["Welcome back"], vec!["Welcome back"], vec!["Welcome back"]]),
        ..Script::default()
    });
    let out = run(&mut d, vec![no_message(30)]).await;
    assert!(out[0].ok, "{:?}", out[0]);
}

#[tokio::test]
async fn no_message_ignores_a_starting_message_the_page_re_renders_mid_step() {
    // "Welcome back" was showing at the step's start; a partial postback
    // re-adds it, so the observer records it and the click reports it as new.
    // It is not new.
    let (mut d, _) = browser(Script {
        messages: VecDeque::from([vec!["Welcome back"], vec!["Welcome back"], vec!["Welcome back"], vec!["Welcome back"]]),
        reads: VecDeque::from([seen(&[], &[]), seen(&["Welcome back"], &["Welcome back"])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), no_message(30)]).await;
    assert!(out[1].ok, "{:?}", out[1]);
}

#[tokio::test]
async fn no_message_still_fails_on_a_new_message_beside_a_starting_one() {
    let (mut d, _) = browser(Script {
        messages: VecDeque::from([vec!["Welcome back"], vec!["Welcome back"], vec!["Welcome back"]]),
        reads: VecDeque::from([seen(&[], &[]), seen(&[], &["Welcome back", "Save failed"])]),
        ..Script::default()
    });
    let out = run(&mut d, vec![click(), no_message(30)]).await;
    assert!(!out[1].ok, "{:?}", out[1]);
    assert!(out[1].detail.contains("Save failed"), "{}", out[1].detail);
}

#[test]
fn no_message_within_ms_cap() {
    assert_eq!(MAX_NO_MESSAGE_MS, 10_000);
    assert!(action(json!({ "kind": "expect_no_message", "within_ms": 10_000 })).validate().is_ok());
    let why = action(json!({ "kind": "expect_no_message", "within_ms": 10_001 })).validate().unwrap_err();
    assert!(why.contains("10001") && why.contains("10000"), "{why}");
    assert!(action(json!({ "kind": "expect_no_message" })).validate().is_ok());
}

// ------------------------------------------------------------------- the rules

#[test]
fn both_checks_are_checks_that_do_not_change_the_page_and_are_not_guard_actions() {
    for v in [json!({ "kind": "expect_text_seen", "value": "v" }), json!({ "kind": "expect_no_message" })] {
        let a = action(v.clone());
        assert!(a.is_check(), "{v}");
        assert!(!v2_lib::autorun::runner::changes_the_page(&a), "{v}");
        let guard = action(json!({ "kind": "when_visible", "selector": { "css": "#x" }, "then": [v] }));
        assert!(guard.validate().is_err(), "a guard may not hold a check");
    }
    assert!(action(json!({ "kind": "expect_text_seen", "value": "  " })).validate().is_err());
}

#[test]
fn expect_text_seen_round_trips_with_its_defaults() {
    let a = action(json!({ "kind": "expect_text_seen", "value": "Saved" }));
    assert_eq!(a, Action::ExpectTextSeen { value: "Saved".into(), contains: false, selector: None, timeout_ms: None });
    assert_eq!(serde_json::to_value(&a).unwrap(), json!({ "kind": "expect_text_seen", "value": "Saved", "contains": false }));
}

#[tokio::test]
async fn a_step_without_the_checks_never_arms_the_observer() {
    // Discovery's reads and every other step leave the page's DOM alone.
    let (mut d, shared) = browser(Script::default());
    let out = run(&mut d, vec![click()]).await;
    assert!(out[0].ok, "{:?}", out[0]);
    assert_eq!(shared.lock().unwrap().log, "");
    let mut d = FakePage::default().driver();
    v2_lib::browser::page_messages::read_page_messages(&mut d).await;
    assert!(d.calls_to("Runtime.evaluate").iter().all(|p| p["expression"] != OBSERVER_JS));
}

#[test]
fn observer_js_never_reads_input_values() {
    for js in [OBSERVER_JS, READ_JS, STOP_JS] {
        // No value of a control is read, and no text of one either.
        for banned in [".value", "innerText", "innerHTML", "outerHTML", "valueAsNumber", "selectedOptions"] {
            assert!(!js.contains(banned), "the observer reads {banned}");
        }
        // The one value read is the label of a button an input draws.
        assert_eq!(js.matches("getAttribute('value')").count(), 1, "a value is read in more than one place");
        assert!(js.contains("/^(submit|button|reset)$/i.test"), "the label read is not limited to buttons");
        assert!(js.contains(&format!("'{BINDING}'")), "the script and the runner name different bindings");
        for skipped in ["INPUT: 1", "TEXTAREA: 1", "SELECT: 1", "OPTION: 1", "contenteditable", "password"] {
            assert!(js.contains(skipped), "the observer does not skip {skipped}");
        }
    }
}

#[test]
fn the_observer_uses_the_message_rule_the_page_read_does() {
    let rules = include_str!("../../src/browser/message_rules.js");
    assert!(rules.contains("MESSAGE_CLASS"));
    for js in [OBSERVER_JS, READ_JS, v2_lib::browser::page_messages::READ_JS] {
        assert!(js.contains(rules), "a copy of the message rule has drifted");
    }
}

// ------------------------------------------------------------------- bounds

#[test]
fn seen_is_bounded() {
    let mut a = Seen::default();
    let many: Vec<String> = (0..MAX_SEEN + 100).map(|i| format!("text {i}")).collect();
    merge(&mut a, Seen { texts: many.clone(), messages: many, truncated: false });
    assert_eq!(a.texts.len(), MAX_SEEN);
    assert_eq!(a.messages.len(), MAX_SEEN);
    assert!(a.truncated);

    // A full record that is merged nothing new stays whole and is not cut by it.
    let mut b = Seen::default();
    merge(&mut b, Seen { texts: vec!["a".into(), "a".into(), "  b \n c ".into()], ..Seen::default() });
    assert_eq!(b.texts, vec!["a".to_string(), "b c".to_string()]);
    assert!(!b.truncated);
}

#[test]
fn a_kept_text_is_cut_to_300_characters() {
    let mut a = Seen::default();
    merge(&mut a, Seen { texts: vec!["é".repeat(500)], ..Seen::default() });
    assert_eq!(a.texts[0].chars().count(), MAX_SEEN_CHARS);
}

#[test]
fn a_cut_record_stays_cut_when_merged() {
    let mut a = Seen::default();
    merge(&mut a, Seen { truncated: true, ..Seen::default() });
    merge(&mut a, Seen::default());
    assert!(a.truncated);
}
