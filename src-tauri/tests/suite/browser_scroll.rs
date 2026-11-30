//! `scroll`: bring an element into view, or take the page, or a box on it,
//! to its top or bottom. Against the scripted fake page; nothing here opens
//! a browser.

use crate::common::{ready_probe, FakePage, ScriptedDriver};
use serde_json::{json, Value};
use v2_lib::browser::actions::{execute_with, Action};
use v2_lib::browser::scroll::{INTO_VIEW_JS, NEEDS_ONE, NOTHING_TO_SCROLL, SCROLL_TO_JS, WITHIN_NEEDS_TO};
use v2_lib::browser::timing::Timing;

fn quick() -> Timing {
    Timing { action_ms: 300, expect_ms: 300, nav_ms: 300, poll_ms: 10, highlight_ms: 0, lease_wait_ms: 300 }
}

fn scroll(v: Value) -> Action {
    let mut full = json!({ "kind": "scroll" });
    full.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
    serde_json::from_value(full).unwrap()
}

/// The page, except that a scroll to an end answers `moved`.
fn driver(page: FakePage, moved: bool) -> ScriptedDriver {
    ScriptedDriver::new(move |method, params| {
        if method == "Runtime.callFunctionOn" && params["functionDeclaration"] == SCROLL_TO_JS {
            return Ok(json!({ "result": { "value": moved } }));
        }
        page.answer(method, params)
    })
}

/// The functions the page was asked to run, in order.
fn functions(d: &ScriptedDriver) -> Vec<String> {
    d.calls_to("Runtime.callFunctionOn")
        .iter()
        .filter_map(|p| p["functionDeclaration"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn scroll_validate_needs_one() {
    assert_eq!(scroll(json!({})).validate().unwrap_err(), NEEDS_ONE);
    let both = scroll(json!({ "selector": { "css": "#a" }, "to": "top" }));
    assert_eq!(both.validate().unwrap_err(), NEEDS_ONE);
    assert!(scroll(json!({ "selector": { "css": "#a" } })).validate().is_ok());
    assert!(scroll(json!({ "to": "bottom" })).validate().is_ok());
    assert!(scroll(json!({ "selector": {} })).validate().unwrap_err().contains("role, text or css"));
}

#[test]
fn scroll_validate_within_only_with_to() {
    let bad = scroll(json!({ "selector": { "css": "#a" }, "within": { "css": "#box" } }));
    assert_eq!(bad.validate().unwrap_err(), WITHIN_NEEDS_TO);
    let ok = scroll(json!({ "to": "top", "within": { "css": "#box" } }));
    assert!(ok.validate().is_ok());
    assert_eq!(ok.targets().len(), 1);
    assert!(!ok.is_check());
    assert_eq!(
        serde_json::to_value(&ok).unwrap(),
        json!({ "kind": "scroll", "to": "top", "within": { "css": "#box" } })
    );
}

#[tokio::test]
async fn scroll_selector_runs_scrollintoview() {
    let mut d = driver(FakePage::default(), true);
    let out = execute_with(&mut d, &scroll(json!({ "selector": { "css": "#row" } })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, "scrolled #row into view");
    assert!(functions(&d).iter().any(|f| f == INTO_VIEW_JS), "{:?}", functions(&d).len());
    assert!(INTO_VIEW_JS.contains("scrollIntoView") && INTO_VIEW_JS.contains("'center'") && INTO_VIEW_JS.contains("'instant'"));
    let on = d.calls_to("Runtime.callFunctionOn").into_iter().find(|p| p["functionDeclaration"] == INTO_VIEW_JS).unwrap();
    assert_eq!(on["objectId"], "el-0", "it ran on the one element found");
}

#[tokio::test]
async fn scroll_to_bottom_of_page() {
    let mut d = driver(FakePage::default(), true);
    let out = execute_with(&mut d, &scroll(json!({ "to": "bottom" })), &quick()).await;
    assert!(out.ok && out.detail == "scrolled to the bottom of the page", "{}", out.detail);
    let call = d.calls_to("Runtime.callFunctionOn").into_iter().find(|p| p["functionDeclaration"] == SCROLL_TO_JS).unwrap();
    assert_eq!(call["objectId"], "doc", "the page's own document");
    assert_eq!(call["arguments"][0]["value"], json!(true));

    let mut d = driver(FakePage::default(), true);
    let out = execute_with(&mut d, &scroll(json!({ "to": "top", "within": { "css": "#box" } })), &quick()).await;
    assert!(out.ok && out.detail == "scrolled to the top of #box", "{}", out.detail);
    let call = d.calls_to("Runtime.callFunctionOn").into_iter().find(|p| p["functionDeclaration"] == SCROLL_TO_JS).unwrap();
    assert_eq!(call["objectId"], "el-0", "the box, not the page");
    assert_eq!(call["arguments"][0]["value"], json!(false));
}

#[tokio::test]
async fn scroll_nothing_to_scroll_passes() {
    let mut d = driver(FakePage::default(), false);
    let out = execute_with(&mut d, &scroll(json!({ "to": "bottom", "within": { "css": "#box" } })), &quick()).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(out.detail, NOTHING_TO_SCROLL);
}

#[tokio::test]
async fn scroll_selector_no_match_fails_like_click() {
    let click = Action::Click { selector: "#nope".into() };
    let mut d = FakePage { found: 0, ..FakePage::default() }.driver();
    let clicked = execute_with(&mut d, &click, &quick()).await;
    let mut d = driver(FakePage { found: 0, ..FakePage::default() }, true);
    let out = execute_with(&mut d, &scroll(json!({ "selector": "#nope" })), &quick()).await;
    assert!(!out.ok && out.detail.contains("not found") && out.detail.contains("#nope"), "{}", out.detail);
    assert_eq!(out.detail, clicked.detail, "the click's own words");
    assert!(!functions(&d).iter().any(|f| f == INTO_VIEW_JS));
}

/// Scrolling touches nothing: a disabled or covered element, or a box in a
/// disabled fieldset, is brought into view all the same.
#[tokio::test]
async fn scroll_works_on_a_disabled_or_covered_target() {
    let mut disabled = ready_probe();
    disabled["enabled"] = json!(false);
    let mut covered = ready_probe();
    covered["hit"] = json!(false);
    covered["covered_by"] = json!("div.modal-backdrop");
    for probe in [disabled, covered] {
        let mut d = driver(FakePage { probes: vec![probe], ..FakePage::default() }, true);
        let out = execute_with(&mut d, &scroll(json!({ "selector": { "css": "#approve" } })), &quick()).await;
        assert!(out.ok && out.detail == "scrolled #approve into view", "{}", out.detail);
        assert!(functions(&d).iter().any(|f| f == INTO_VIEW_JS));
    }
    let mut disabled = ready_probe();
    disabled["enabled"] = json!(false);
    let mut d = driver(FakePage { probes: vec![disabled], ..FakePage::default() }, true);
    let out = execute_with(&mut d, &scroll(json!({ "to": "bottom", "within": { "css": "#list" } })), &quick()).await;
    assert!(out.ok && out.detail == "scrolled to the bottom of #list", "{}", out.detail);
}

#[tokio::test]
async fn scroll_with_several_matches_fails_like_click() {
    let click = Action::Click { selector: serde_json::from_value(json!({ "css": "li" })).unwrap() };
    let mut d = FakePage { found: 3, ..FakePage::default() }.driver();
    let clicked = execute_with(&mut d, &click, &quick()).await;
    let mut d = driver(FakePage { found: 3, ..FakePage::default() }, true);
    let out = execute_with(&mut d, &scroll(json!({ "selector": { "css": "li" } })), &quick()).await;
    assert!(!out.ok, "{}", out.detail);
    assert_eq!(out.detail, clicked.detail);
}
