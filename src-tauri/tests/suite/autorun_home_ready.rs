//! A trip that starts on the home page waits for its late content
//! (`home_ready`) before its first click, and a pop-up over the menu is
//! closed before the click. The error messages closed are on the case.

use crate::common::{quick, ready_probe, ScriptedDriver};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use v2_lib::autorun::closed_errors::{collecting, ClosedErrors};
use v2_lib::autorun::lease::{Held, Holder};
use v2_lib::autorun::nav::{go_to_module_stoppable, ModulePath, Route, TripFrom};
use v2_lib::autorun::recipe::{save_recipe, SignInRecipe};
use v2_lib::autorun::runner::AFTER_STOP;
use v2_lib::autorun::{CaseRecord, CaseScript};

const ORG: &str = "acme";
const PROJECT: &str = "Web";
const ERR: &str = "page load error";

/// The home page: its content (`#content`) comes on the `after`th look (or
/// never), an error message (`#err`, closed by `#err-ok`) may be up and
/// covers the menu while it is, `#leave` goes to the area and `#save`
/// raises the message again.
#[derive(Clone)]
struct Site {
    after: Arc<AtomicUsize>,
    looks: Arc<AtomicUsize>,
    error: Arc<AtomicBool>,
    /// The message is up and covers nothing.
    aside: Arc<AtomicBool>,
    path: Arc<Mutex<String>>,
    clicks: Arc<Mutex<Vec<String>>>,
    /// Set at the second look for the content.
    stop: Arc<AtomicBool>,
    stops: Arc<AtomicBool>,
}

impl Site {
    fn looks(&self) -> usize {
        self.looks.load(Ordering::SeqCst)
    }
    fn clicks(&self) -> Vec<String> {
        self.clicks.lock().unwrap().clone()
    }
}

const NEVER: usize = usize::MAX;

fn site(after: usize) -> (ScriptedDriver, Site) {
    let s = Site {
        after: Arc::new(AtomicUsize::new(after)),
        looks: Arc::default(),
        error: Arc::default(),
        aside: Arc::default(),
        path: Arc::new(Mutex::new("/".to_string())),
        clicks: Arc::default(),
        stop: Arc::default(),
        stops: Arc::default(),
    };
    let page = s.clone();
    let mut css = String::new();
    let mut probed = String::new();
    let mut waited = false;
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let object = params["objectId"].as_str().unwrap_or("").to_string();
        let up = page.error.load(Ordering::SeqCst);
        Ok(match method {
            "Page.navigate" => {
                waited = false;
                *page.path.lock().unwrap() = v2_lib::autorun::nav::path_of(params["url"].as_str().unwrap_or(""));
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                json!({ "result": { "value": format!("https://hr.example.internal{}", page.path.lock().unwrap()) } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmHomeWaited = true" => {
                waited = true;
                json!({ "result": { "value": true } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmHomeWaited === true" => {
                json!({ "result": { "value": waited } })
            }
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Accessibility.getFullAXTree" => json!({ "nodes": [] }),
            "Network.getAllCookies" => json!({ "cookies": [] }),
            "DOM.describeNode" => json!({ "node": { "backendNodeId": 7 } }),
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => {
                probed = object;
                let mut probe = ready_probe();
                if up && probed != "css:#err-ok" && !page.aside.load(Ordering::SeqCst) {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div.bootbox.modal");
                }
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS
                    || f == v2_lib::browser::input::SHOWN_JS
                    || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && object == "doc" => {
                css = params["arguments"][0]["value"].as_str().unwrap().to_string();
                if css == "#content" {
                    let n = page.looks.fetch_add(1, Ordering::SeqCst) + 1;
                    if n >= 2 && page.stops.load(Ordering::SeqCst) {
                        page.stop.store(true, Ordering::SeqCst);
                    }
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let there = match css.as_str() {
                    "#content" => page.looks.load(Ordering::SeqCst) >= page.after.load(Ordering::SeqCst),
                    "#err" | "#err-ok" => up,
                    _ => true,
                };
                let one = json!({ "name": "0", "value": { "objectId": format!("css:{css}") } });
                json!({ "result": if there { vec![one] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                page.clicks.lock().unwrap().push(probed.trim_start_matches("css:").to_string());
                match probed.as_str() {
                    "css:#err-ok" => page.error.store(false, Ordering::SeqCst),
                    "css:#leave" => *page.path.lock().unwrap() = "/hr/leave".to_string(),
                    "css:#save" => {}
                    _ => {}
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    let mut d = d;
    d.on_every_call_events.push((
        "Page.navigate".into(),
        v2_lib::browser::cdp::Event {
            method: "Page.lifecycleEvent".into(),
            params: json!({ "frameId": "F", "loaderId": "L", "name": "load" }),
        },
    ));
    (d, s)
}

fn recipe_value() -> Value {
    json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "signed_in": { "css": "#marker" },
        "close_when_shown": [
            { "name": ERR, "error": true, "shown": { "css": "#err" }, "close": { "css": "#err-ok" } }
        ],
        "home_ready": { "shown": { "css": "#content" }, "within_ms": 1000 }
    })
}

fn recipe() -> SignInRecipe {
    serde_json::from_value(recipe_value()).unwrap()
}

fn path() -> ModulePath {
    serde_json::from_value(json!({
        "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave",
        "recorded": "2026-12-29T10:00:00Z"
    }))
    .unwrap()
}

/// The route, with the content waited for no longer than `within_ms`.
fn route(within_ms: u32) -> Route {
    let mut r = Route::new(&recipe(), path());
    r.home.home_ready.as_mut().unwrap().within_ms = within_ms;
    r
}

async fn go(
    d: &mut ScriptedDriver,
    route: &Route,
    from: TripFrom,
    cancel: Option<&AtomicBool>,
) -> (Result<String, String>, ClosedErrors) {
    let mut notes = Vec::new();
    let (out, closed) = collecting(go_to_module_stoppable(d, route, from, &quick(), cancel, &mut notes)).await;
    (out.map_err(|f| f.reason), closed)
}

fn arrived() -> Result<String, String> {
    Ok("/hr/leave".to_string())
}

#[tokio::test]
async fn late_content_is_waited_for_before_the_first_click() {
    let (mut d, s) = site(4);
    let (out, _) = go(&mut d, &route(5_000), TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert!(s.looks() >= 4, "{}", s.looks());
    assert_eq!(s.clicks(), vec!["#leave"]);
}

#[tokio::test]
async fn content_that_never_comes_costs_the_limit_once_and_fails_nothing() {
    let (mut d, s) = site(NEVER);
    let began = Instant::now();
    let (out, _) = go(&mut d, &route(400), TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert!(began.elapsed() >= Duration::from_millis(400), "{:?}", began.elapsed());
    // The same page load again: looked at once, not waited for.
    *s.path.lock().unwrap() = "/".to_string();
    let before = s.looks();
    let began = Instant::now();
    let (out, _) = go(&mut d, &route(5_000), TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert_eq!(s.looks(), before + 1);
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
}

#[tokio::test]
async fn content_that_is_there_costs_one_look() {
    let (mut d, s) = site(0);
    let (out, _) = go(&mut d, &route(5_000), TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert_eq!(s.looks(), 1);
}

/// Both sides draw into the same place, so the side does not matter.
#[tokio::test]
async fn it_is_waited_for_on_both_sides() {
    for side in ["Admin", "Self Service"] {
        let (mut d, s) = site(3);
        let mut r = route(5_000);
        r.path.mode = Some(side.to_string());
        let (out, _) = go(&mut d, &r, TripFrom::SignIn, None).await;
        assert_eq!(out, arrived(), "{side}");
        assert!(s.looks() >= 3, "{side}");
    }
}

#[tokio::test]
async fn an_error_message_ends_the_wait_at_once_and_is_closed_before_the_click() {
    let (mut d, s) = site(NEVER);
    s.error.store(true, Ordering::SeqCst);
    let began = Instant::now();
    let (out, closed) = go(&mut d, &route(10_000), TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    assert_eq!(s.clicks(), vec!["#err-ok", "#leave"]);
    assert_eq!(closed, BTreeMap::from([(ERR.to_string(), 1)]));
}

#[tokio::test]
async fn a_stop_ends_the_wait_and_no_click_is_made() {
    let (mut d, s) = site(NEVER);
    s.stops.store(true, Ordering::SeqCst);
    let began = Instant::now();
    let (out, _) = go(&mut d, &route(10_000), TripFrom::SignIn, Some(&s.stop)).await;
    assert_eq!(out, Err(AFTER_STOP.to_string()));
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    assert!(s.clicks().is_empty());
}

#[tokio::test]
async fn a_recipe_without_it_and_a_trip_from_elsewhere_look_at_nothing() {
    let (mut d, s) = site(NEVER);
    let mut r = route(5_000);
    r.home.home_ready = None;
    assert_eq!(go(&mut d, &r, TripFrom::SignIn, None).await.0, arrived());
    assert_eq!(s.looks(), 0);
    let (mut d, s) = site(NEVER);
    *s.path.lock().unwrap() = "/hr/other".to_string();
    assert_eq!(go(&mut d, &route(5_000), TripFrom::Elsewhere, None).await.0, arrived());
    assert_eq!(s.looks(), 0);
}

#[tokio::test]
async fn a_message_over_a_menu_click_is_closed_and_the_trip_arrives() {
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    let mut r = route(5_000);
    r.home.home_ready = None;
    let (out, closed) = go(&mut d, &r, TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert_eq!(s.clicks(), vec!["#err-ok", "#leave"]);
    assert_eq!(closed[ERR], 1);
}

/// One that covers nothing is closed before the click all the same: it is
/// not waited for to get in the way.
#[tokio::test]
async fn a_message_beside_the_menu_is_closed_before_the_click() {
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.aside.store(true, Ordering::SeqCst);
    let mut r = route(5_000);
    r.home.home_ready = None;
    let (out, closed) = go(&mut d, &r, TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert_eq!(s.clicks(), vec!["#err-ok", "#leave"]);
    assert_eq!(closed[ERR], 1);
}

/// One closed on the trip and one before a step are both on the record, and
/// the report says so. The verdict is as it would have been.
#[tokio::test]
async fn what_the_trip_and_the_steps_closed_is_on_the_record_and_the_report() {
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    // The message comes up again on arrival, over the step's button.
    let error = s.error.clone();
    let probed = Arc::new(AtomicBool::new(false));
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "Save", "steps": [
            { "step_number": 1, "actions": [ { "kind": "click", "selector": { "css": "#save" } } ] }
        ]
    }))
    .unwrap();
    let mut lease = Held::new(Holder::Case { run: String::new() }, quick().lease_wait());
    let route = route(5_000);
    let cancel = AtomicBool::new(false);
    let mut on_step = |step: i32| {
        if step == 1 && !probed.swap(true, Ordering::SeqCst) {
            error.store(true, Ordering::SeqCst);
        }
    };
    let record: CaseRecord = v2_lib::autorun::replay::run_case_as(
        &mut d, dir.path(), ORG, PROJECT, &mut lease, &script, None, Some(&route), &quick(), &cancel, false, &mut on_step,
    )
    .await;
    assert_eq!(record.closed_errors, BTreeMap::from([(ERR.to_string(), 2)]), "{:?}", record.steps);
    assert!(record.steps.iter().flat_map(|s| &s.outcomes).all(|o| o.ok), "{:?}", record.steps);
    assert_eq!(record.proposed, "", "a script that checks nothing proposes nothing, closed or not");

    let run = v2_lib::autorun::LocalRun {
        video_unavailable: false,
        changed_cases: vec![],
        suite: None,
        id: "run-h".into(),
        pbi_id: 42,
        started_at: "1700000000000".into(),
        cases: vec![record.clone()],
        mode: "unattended".into(),
        published: None,
        environment: None,
        resets: vec![],
        network_pauses: vec![],
    };
    let html = v2_lib::autorun::report::build_with_downloads(&run, &[], "29 Dec 2026", &|_| false, &|_| None);
    assert!(html.contains("<strong>Error pop-up closed:</strong>"), "{html}");
    assert!(html.contains("page load error (2 times). The result was not changed"), "{html}");

    let text = serde_json::to_string(&record).unwrap();
    assert!(text.contains("\"closed_errors\":{\"page load error\":2}"), "{text}");
    let mut old = serde_json::to_value(&record).unwrap();
    old.as_object_mut().unwrap().remove("closed_errors");
    let old: CaseRecord = serde_json::from_value(old).unwrap();
    assert!(old.closed_errors.is_empty());
    assert!(!serde_json::to_string(&old).unwrap().contains("closed_errors"));
}

#[tokio::test]
async fn an_inner_collection_counts_for_the_outer_one_and_take_starts_again() {
    use v2_lib::autorun::closed_errors::{note, take};
    let (_, outer) = collecting(async {
        note("a");
        assert_eq!(take(), BTreeMap::from([("a".to_string(), 1)]));
        let (_, inner) = collecting(async { note("b") }).await;
        assert_eq!(inner, BTreeMap::from([("b".to_string(), 1)]));
    })
    .await;
    assert_eq!(outer, BTreeMap::from([("b".to_string(), 1)]));
    // Outside any collection a note goes nowhere.
    note("c");
    assert!(take().is_empty());
}
