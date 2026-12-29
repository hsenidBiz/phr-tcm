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
pub(crate) const ERR: &str = "page load error";

/// The home page: its content (`#content`) comes on the `after`th look (or
/// never), an error message (`#err`, closed by `#err-ok`) may be up and
/// covers the menu while it is, `#leave` goes to the area and `#save`
/// raises the message again.
#[derive(Clone)]
pub(crate) struct Site {
    pub(crate) after: Arc<AtomicUsize>,
    pub(crate) looks: Arc<AtomicUsize>,
    pub(crate) error: Arc<AtomicBool>,
    /// The message is up and covers nothing.
    pub(crate) aside: Arc<AtomicBool>,
    pub(crate) path: Arc<Mutex<String>>,
    pub(crate) clicks: Arc<Mutex<Vec<String>>>,
    /// Set at the second look for the content.
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) stops: Arc<AtomicBool>,
    /// The side the account is on (`#admin-shown` / `#ss-shown`).
    mode: Arc<Mutex<String>>,
    /// `#loader` is up until this many looks for the content.
    loading_until: Arc<AtomicUsize>,
    /// A click on `#err-ok` does nothing.
    pub(crate) stuck: Arc<AtomicBool>,
    /// The click on `#leave` that arrives (1: the first).
    arrive_on: Arc<AtomicUsize>,
    /// Looks there had been for the content when `#leave` was clicked.
    looks_at_leave: Arc<AtomicUsize>,
    /// Until this moment the message covers the page, stuck or not.
    cover_until: Arc<Mutex<Option<Instant>>>,
    /// A click on `#save` takes the content away and asks the run to stop
    /// at the next look for it.
    pub(crate) gone_on_save: Arc<AtomicBool>,
    /// A load of a page takes the content away, and asks to stop, as
    /// `gone_on_save` does.
    gone_on_load: Arc<AtomicBool>,
    /// A click on `#save` puts `#loader` up for this long.
    pub(crate) loads_for: Arc<AtomicUsize>,
    loading_till: Arc<Mutex<Option<Instant>>>,
}

impl Site {
    fn looks(&self) -> usize {
        self.looks.load(Ordering::SeqCst)
    }
    fn clicks(&self) -> Vec<String> {
        self.clicks.lock().unwrap().clone()
    }
}

pub(crate) const NEVER: usize = usize::MAX;

pub(crate) fn site(after: usize) -> (ScriptedDriver, Site) {
    let s = Site {
        after: Arc::new(AtomicUsize::new(after)),
        looks: Arc::default(),
        error: Arc::default(),
        aside: Arc::default(),
        path: Arc::new(Mutex::new("/".to_string())),
        clicks: Arc::default(),
        stop: Arc::default(),
        stops: Arc::default(),
        mode: Arc::new(Mutex::new("Admin".to_string())),
        loading_until: Arc::default(),
        stuck: Arc::default(),
        arrive_on: Arc::new(AtomicUsize::new(1)),
        looks_at_leave: Arc::default(),
        cover_until: Arc::default(),
        gone_on_save: Arc::default(),
        gone_on_load: Arc::default(),
        loads_for: Arc::default(),
        loading_till: Arc::default(),
    };
    let mut leaves = 0;
    let mut first_of_stop = 0;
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
                if page.gone_on_load.load(Ordering::SeqCst) {
                    page.after.store(NEVER, Ordering::SeqCst);
                    page.stops.store(true, Ordering::SeqCst);
                }
                let to = v2_lib::autorun::nav::path_of(params["url"].as_str().unwrap_or(""));
                // The login address sends a signed-in browser on to the home page.
                *page.path.lock().unwrap() = if to == "/login" { "/hr/home".to_string() } else { to };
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
                let covered = page.cover_until.lock().unwrap().is_some_and(|t| Instant::now() < t);
                if (covered || (up && !page.aside.load(Ordering::SeqCst) && page.cover_until.lock().unwrap().is_none()))
                    && probed != "css:#err-ok"
                {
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
                    if page.stops.load(Ordering::SeqCst) && first_of_stop == 0 {
                        first_of_stop = n;
                    }
                    if first_of_stop != 0 && n >= first_of_stop.max(2) {
                        page.stop.store(true, Ordering::SeqCst);
                    }
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let there = match css.as_str() {
                    "#content" => page.looks.load(Ordering::SeqCst) >= page.after.load(Ordering::SeqCst),
                    "#err" | "#err-ok" => up,
                    "#loader" => {
                        page.looks.load(Ordering::SeqCst) < page.loading_until.load(Ordering::SeqCst)
                            || page.loading_till.lock().unwrap().is_some_and(|t| Instant::now() < t)
                    }
                    "#nothing" => false,
                    "#admin-shown" => *page.mode.lock().unwrap() == "Admin",
                    "#ss-shown" => *page.mode.lock().unwrap() == "Self Service",
                    _ => true,
                };
                let one = json!({ "name": "0", "value": { "objectId": format!("css:{css}") } });
                json!({ "result": if there { vec![one] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                page.clicks.lock().unwrap().push(probed.trim_start_matches("css:").to_string());
                match probed.as_str() {
                    "css:#err-ok" => {
                        if !page.stuck.load(Ordering::SeqCst) {
                            page.error.store(false, Ordering::SeqCst);
                        }
                    }
                    "css:#leave" => {
                        page.looks_at_leave.store(page.looks.load(Ordering::SeqCst), Ordering::SeqCst);
                        leaves += 1;
                        if leaves >= page.arrive_on.load(Ordering::SeqCst) {
                            *page.path.lock().unwrap() = "/hr/leave".to_string();
                        }
                    }
                    "css:#to-ss" => *page.mode.lock().unwrap() = "Self Service".to_string(),
                    "css:#to-admin" => *page.mode.lock().unwrap() = "Admin".to_string(),
                    "css:#save" => {
                        let ms = page.loads_for.load(Ordering::SeqCst) as u64;
                        if ms > 0 {
                            *page.loading_till.lock().unwrap() = Some(Instant::now() + Duration::from_millis(ms));
                        }
                        if page.gone_on_save.load(Ordering::SeqCst) {
                            page.after.store(NEVER, Ordering::SeqCst);
                            page.stops.store(true, Ordering::SeqCst);
                            // Back on the home page, a new load: its content
                            // still to come.
                            waited = false;
                            *page.path.lock().unwrap() = "/".to_string();
                        }
                    }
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

pub(crate) fn recipe_value() -> Value {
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

pub(crate) fn recipe() -> SignInRecipe {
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

// ------------------------------------------------- which home, and how long

use crate::autorun_menu_setup::FakeBrowser;
use v2_lib::autorun::nav::{reach_module_noted_stoppable, reach_module_stoppable};
use v2_lib::browser::cdp::Driver;

/// The recipe's home is a login address that lands elsewhere, with two sides.
fn login_recipe() -> SignInRecipe {
    let mut v = recipe_value();
    v["start_url"] = json!("https://hr.example.internal/login");
    v["modes"] = json!([
        { "name": "Admin", "shown": { "css": "#admin-shown" }, "switch": { "css": "#to-admin" } },
        { "name": "Self Service", "shown": { "css": "#ss-shown" }, "switch": { "css": "#to-ss" } }
    ]);
    serde_json::from_value(v).unwrap()
}

fn route_of(recipe: &SignInRecipe, path: ModulePath, within_ms: u32) -> Route {
    let mut r = Route::new(recipe, path);
    r.home.home_ready.as_mut().unwrap().within_ms = within_ms;
    r
}

fn at(s: &Site, path: &str) {
    *s.path.lock().unwrap() = path.to_string();
}

#[tokio::test]
async fn a_side_switch_is_waited_after_whatever_the_address() {
    let (mut d, s) = site(4);
    at(&s, "/hr/home");
    let mut to = path();
    to.mode = Some("Self Service".to_string());
    let r = route_of(&login_recipe(), to, 5_000);
    assert_eq!(go(&mut d, &r, TripFrom::Elsewhere, None).await.0, arrived());
    assert!(s.looks_at_leave.load(Ordering::SeqCst) >= 4, "clicked before the content: {:?}", s.clicks());
}

#[tokio::test]
async fn home_is_known_by_the_paths_recorded_start() {
    let (mut d, s) = site(4);
    at(&s, "/hr/home");
    let mut to = path();
    to.start = "/hr/home".to_string();
    let r = route_of(&login_recipe(), to, 5_000);
    assert_eq!(go(&mut d, &r, TripFrom::Elsewhere, None).await.0, arrived());
    assert!(s.looks_at_leave.load(Ordering::SeqCst) >= 4, "{:?}", s.clicks());
}

#[tokio::test]
async fn home_is_known_by_where_a_home_load_landed() {
    let (mut d, s) = site(4);
    at(&s, "/hr/home");
    d.note_home_path("/hr/home".to_string());
    let r = route_of(&login_recipe(), path(), 5_000);
    assert_eq!(go(&mut d, &r, TripFrom::Elsewhere, None).await.0, arrived());
    assert!(s.looks_at_leave.load(Ordering::SeqCst) >= 4, "{:?}", s.clicks());
}

#[tokio::test]
async fn a_recorded_start_that_is_not_home_is_not_waited_for() {
    let (mut d, s) = site(NEVER);
    at(&s, "/hr/screen");
    d.note_home_path("/hr/home".to_string());
    let mut to = path();
    to.start = "/hr/screen".to_string();
    let r = route_of(&login_recipe(), to, 5_000);
    assert_eq!(go(&mut d, &r, TripFrom::SignIn, None).await.0, arrived());
    assert_eq!(s.looks(), 0);
}

#[tokio::test]
async fn content_that_came_marks_the_page_as_waited_for() {
    let (mut d, s) = site(0);
    assert_eq!(go(&mut d, &route(5_000), TripFrom::SignIn, None).await.0, arrived());
    // Opening a screen empties the same container in the same document.
    s.after.store(NEVER, Ordering::SeqCst);
    at(&s, "/");
    let before = s.looks();
    let began = Instant::now();
    assert_eq!(go(&mut d, &route(5_000), TripFrom::SignIn, None).await.0, arrived());
    assert_eq!(s.looks(), before + 1);
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
}

/// The same message is raised by a background call while the content is
/// still coming.
#[tokio::test]
async fn with_a_loading_indicator_up_an_error_message_does_not_end_the_wait() {
    let (mut d, s) = site(5);
    s.loading_until.store(5, Ordering::SeqCst);
    s.error.store(true, Ordering::SeqCst);
    let mut v = recipe_value();
    v["wait_while_shown"] = json!([ { "name": "page loader", "shown": { "css": "#loader" } } ]);
    let r = route_of(&serde_json::from_value(v).unwrap(), path(), 5_000);
    let (out, closed) = go(&mut d, &r, TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    assert!(s.looks_at_leave.load(Ordering::SeqCst) >= 5, "{}", s.looks_at_leave.load(Ordering::SeqCst));
    assert_eq!(closed[ERR], 1);
}

#[tokio::test]
async fn a_wait_that_timed_out_is_not_repeated_on_the_same_trip() {
    let (mut d, s) = site(NEVER);
    s.arrive_on.store(2, Ordering::SeqCst);
    let began = Instant::now();
    let out = reach_module_stoppable(&mut d, &route(1_500), TripFrom::SignIn, &quick(), None, "test", None).await;
    assert!(out.ok, "{out:?}");
    assert!(began.elapsed() < Duration::from_millis(2_800), "{:?}", began.elapsed());
}

/// A message that will not close is not "handled": the cover is waited out.
#[tokio::test]
async fn a_covered_click_under_a_stuck_message_still_waits_for_the_cover() {
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.stuck.store(true, Ordering::SeqCst);
    *s.cover_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3));
    let mut r = route(5_000);
    r.home.home_ready = None;
    let timing = v2_lib::browser::timing::Timing { nav_ms: 6_000, ..quick() };
    let mut notes = Vec::new();
    let out = v2_lib::autorun::nav::go_to_module_stoppable(&mut d, &r, TripFrom::SignIn, &timing, None, &mut notes).await;
    assert!(out.is_ok(), "{:?}", out.map_err(|f| f.reason));
    assert_eq!(s.clicks().iter().filter(|c| *c == "#leave").count(), 1);
}

#[tokio::test]
async fn a_message_that_would_not_close_is_said_on_the_trip() {
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.stuck.store(true, Ordering::SeqCst);
    s.aside.store(true, Ordering::SeqCst);
    let mut r = route(5_000);
    r.home.home_ready = None;
    let (out, notes) = reach_module_noted_stoppable(&mut d, &r, TripFrom::SignIn, &quick(), None, "test", None).await;
    assert!(out.ok, "{out:?}");
    assert!(out.detail.contains("could not be closed"), "{} {notes:?}", out.detail);
}

/// The assistant is told what a discovery start closed.
#[tokio::test]
async fn a_discovery_start_says_what_it_closed() {
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
    let (d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.aside.store(true, Ordering::SeqCst);
    let mut browser = Some(FakeBrowser {
        d,
        lease: Held::supervised(),
        account: None,
        discovery: Some(discovery_state()),
        guarded_case: None,
        guard_owner: None,
    });
    let key = crate::common::account().key;
    let (status, body) =
        v2_lib::ai_bridge::discover_start_in(&mut browser, dir.path(), ORG, PROJECT, &key, None, &quick()).await;
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let said = v["closed_errors"].as_str().unwrap_or("");
    assert!(said.contains("closed during the run: page load error"), "{body}");
}

fn discovery_state() -> v2_lib::commands::autorun::DiscoveryState {
    v2_lib::commands::autorun::DiscoveryState {
        area: None,
        account: None,
        started_at: 1,
        tried: Vec::new(),
        mapping: None,
        case_id: None,
        no_save: false,
        call_no_save: false,
        call_case_id: None,
        explore: None,
        carried: Vec::new(),
        kept: Default::default(),
        signed_out: false,
        recording: None,
    }
}

#[tokio::test]
async fn a_message_that_would_not_close_is_said_on_the_sign_in() {
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.stuck.store(true, Ordering::SeqCst);
    s.aside.store(true, Ordering::SeqCst);
    let mut lease = Held::supervised();
    let mut signed = None;
    let key = crate::common::account().key;
    let out = v2_lib::autorun::signin::sign_in_leased(&mut d, dir.path(), ORG, PROJECT, &key, &mut lease, &mut signed, &quick())
        .await
        .unwrap();
    assert!(out.ok && out.detail.contains("could not be closed"), "{}", out.detail);
    // Where the sign-in arrived is the application's home.
    assert_eq!(d.home_path().as_deref(), Some("/"));
}

/// A Stop while a menu variant's trip waits ends the trip as a Stop.
#[tokio::test]
async fn a_stop_during_a_variants_wait_is_the_trips_answer() {
    let (mut d, s) = site(0);
    s.gone_on_load.store(true, Ordering::SeqCst);
    let p: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "clicks": [ { "css": "#nothing" } ], "arrived": "/hr/leave",
        "recorded": "2026-12-29T10:00:00Z",
        "variants": [ { "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave" } ]
    }))
    .unwrap();
    let r = route_of(&recipe(), p, 5_000);
    let (out, _) = go(&mut d, &r, TripFrom::SignIn, Some(&s.stop)).await;
    assert!(s.stop.load(Ordering::SeqCst), "the Stop never came: {out:?}");
    assert_eq!(out, Err(v2_lib::autorun::runner::AFTER_STOP.to_string()));
}

/// A message that would not close is not tried again at the trip's next
/// click.
#[tokio::test]
async fn a_stuck_message_costs_a_trip_one_close() {
    let (mut d, s) = site(0);
    s.error.store(true, Ordering::SeqCst);
    s.stuck.store(true, Ordering::SeqCst);
    s.aside.store(true, Ordering::SeqCst);
    let mut p = path();
    p.clicks.insert(0, serde_json::from_value(json!({ "css": "#to-admin" })).unwrap());
    let mut r = route_of(&recipe(), path(), 5_000);
    r.path = p;
    r.home.home_ready = None;
    let (out, _) = go(&mut d, &r, TripFrom::SignIn, None).await;
    assert_eq!(out, arrived());
    let tries = s.clicks().iter().filter(|c| *c == "#err-ok").count();
    // One close of 400 ms, clicked again every 133 ms: a second would make six.
    assert!((1..=4).contains(&tries), "{:?}", s.clicks());
}
