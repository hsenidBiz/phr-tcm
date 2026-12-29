//! An area recorded without its side (Admin, Self Service) or its menu shape
//! learns both from a trip that arrives (`autorun::area_learning`).
//!
//! The fake behaves as the application does: the side is kept on the server,
//! the top bar's link offers the OTHER side (none for an account with one),
//! the Group Menu Items control is in the page on the Admin side only and a
//! change saves and reloads the home page, and a menu of the wrong shape
//! lacks the item.

use crate::common::{quick, ready_probe, ScriptedDriver};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use v2_lib::autorun::menu_setup::CONTROL_STATE_JS;
use v2_lib::autorun::nav::{
    find_area, go_to_module_noted, load_nav, nav_path, put_path, reach_module_noted, reach_module_noted_stoppable,
    ModulePath, Route, TripFrom, TRIED_TWICE,
};
use v2_lib::autorun::recipe::SignInRecipe;
use v2_lib::autorun::runner::AFTER_STOP;
use v2_lib::browser::actions::{ActionOutcome, HIGHLIGHT_JS};
use v2_lib::browser::cdp::{CdpError, Event};
use v2_lib::browser::input::{FOCUS_JS, HAS_FOCUS_JS, PROBE_JS, SHOWN_JS};
use v2_lib::browser::locator::VISIBLE_JS;

const ORG: &str = "acme";
const PROJECT: &str = "Web";
const GROUP: &str = "Group Menu Items";
const ADMIN: &str = "Admin";
const SS: &str = "Self Service";
const AREA: &str = "Leave Requests";

/// The application, and where the area really is in it.
#[derive(Debug, Clone)]
struct World {
    side: &'static str,
    group: bool,
    /// The account may use both sides.
    two_sides: bool,
    path: String,
    area_side: &'static str,
    /// The grouping the area's menu needs; `None` when it does not matter.
    area_group: Option<bool>,
    /// The item is in every menu, and leads elsewhere in the wrong one.
    elsewhere: bool,
    /// Something lies over the item.
    covered: bool,
    signed_out: bool,
    /// The browser dies when the item is looked for in this numbered go.
    dies_at_go: usize,
    goes: Vec<String>,
    fresh: bool,
    dialog: bool,
}

/// Called as the item is looked for, with the go's number.
type OnGo = Box<dyn FnMut(usize) + Send>;

#[derive(Clone)]
struct App {
    w: Arc<Mutex<World>>,
    on_go: Arc<Mutex<Option<OnGo>>>,
    loads: Arc<Mutex<usize>>,
}

impl App {
    fn now(&self) -> World {
        self.w.lock().unwrap().clone()
    }
    /// Each go at the area, as the side and grouping it was made in.
    fn goes(&self) -> Vec<String> {
        self.now().goes
    }
    /// The goes from here on are counted alone, from the home page.
    fn count_again(&self) {
        let mut w = self.w.lock().unwrap();
        (w.goes, w.fresh, w.path) = (vec![], true, "/".to_string());
    }
}

fn world(side: &'static str, group: bool, area_side: &'static str, area_group: Option<bool>) -> World {
    World {
        side,
        group,
        two_sides: true,
        path: "/".to_string(),
        area_side,
        area_group,
        elsewhere: false,
        covered: false,
        signed_out: false,
        dies_at_go: 0,
        goes: vec![],
        fresh: true,
        dialog: false,
    }
}

fn said(side: &str, group: bool) -> String {
    format!("{side}/{}", if group { "grouped" } else { "flat" })
}

fn app(world: World) -> (ScriptedDriver, App) {
    let app = App { w: Arc::new(Mutex::new(world)), on_go: Arc::new(Mutex::new(None)), loads: Arc::default() };
    let it = app.clone();
    let mut sentinel = false;
    let mut probed = String::new();
    let mut last_css = String::new();
    let mut d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let object = params["objectId"].as_str().unwrap_or("").to_string();
        Ok(match method {
            "Page.navigate" => {
                sentinel = false;
                *it.loads.lock().unwrap() += 1;
                let mut w = it.w.lock().unwrap();
                w.dialog = false;
                w.fresh = true;
                w.path = v2_lib::autorun::nav::path_of(params["url"].as_str().unwrap_or(""));
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                json!({ "result": { "value": format!("https://hr.example.internal{}", it.w.lock().unwrap().path) } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmMenuSetup = true" => {
                sentinel = true;
                json!({ "result": { "value": true } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmMenuSetup === true" => {
                json!({ "result": { "value": sentinel } })
            }
            "Runtime.evaluate" => json!({ "result": { "value": null } }),
            "Accessibility.getFullAXTree" => json!({ "nodes": [] }),
            "Network.getAllCookies" => json!({ "cookies": [] }),
            "Runtime.callFunctionOn" if f == PROBE_JS => {
                let mut probe = ready_probe();
                if object == "css:#leave" && it.w.lock().unwrap().covered {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div.veil");
                }
                probed = object;
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn" if f == CONTROL_STATE_JS => {
                json!({ "result": { "value": it.w.lock().unwrap().group } })
            }
            "Runtime.callFunctionOn" if f == VISIBLE_JS || f == SHOWN_JS || f == HIGHLIGHT_JS || f == HAS_FOCUS_JS => {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if f == FOCUS_JS => json!({ "result": { "value": "text" } }),
            "Runtime.callFunctionOn" => {
                if let Some(sel) = params["arguments"][0]["value"].as_str() {
                    last_css = sel.to_string();
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let mut new_go = None;
                let there = {
                    let mut w = it.w.lock().unwrap();
                    if last_css == "#leave" && w.fresh {
                        w.fresh = false;
                        let go = said(w.side, w.group);
                        w.goes.push(go);
                        new_go = Some(w.goes.len());
                    }
                    let right = w.side == w.area_side && w.area_group.map_or(true, |g| g == w.group);
                    match last_css.as_str() {
                        "#leave" if w.dies_at_go != 0 && w.goes.len() >= w.dies_at_go => return Err(CdpError::Closed),
                        "#leave" => !w.signed_out && (right || w.elsewhere),
                        "#marker" => !w.signed_out,
                        // The link offers the other side.
                        "#offer-ss" => w.two_sides && w.side == ADMIN,
                        "#offer-admin" => w.two_sides && w.side == SS,
                        "#SectionWiseMode" => w.side == ADMIN,
                        "#closeprefs" => w.dialog,
                        "#nothing" => false,
                        _ => true,
                    }
                };
                if let Some(n) = new_go {
                    if let Some(hook) = it.on_go.lock().unwrap().as_mut() {
                        hook(n);
                    }
                }
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": format!("css:{last_css}") } })] } else { vec![] } })
            }
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                let mut w = it.w.lock().unwrap();
                match probed.as_str() {
                    "css:#prefslink" => w.dialog = true,
                    "css:#closeprefs" => w.dialog = false,
                    "css:#SectionWiseMode" => {
                        w.group = !w.group;
                        w.dialog = false;
                        w.path = "/".to_string();
                        w.fresh = true;
                        sentinel = false;
                    }
                    "css:#offer-admin" | "css:#offer-ss" => {
                        w.side = if probed == "css:#offer-admin" { ADMIN } else { SS };
                        w.path = "/".to_string();
                        w.fresh = true;
                        sentinel = false;
                    }
                    "css:#leave" => {
                        let right = w.side == w.area_side && w.area_group.map_or(true, |g| g == w.group);
                        w.path = if right { "/hr/leave" } else { "/hr/other" }.to_string();
                    }
                    _ => {}
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    d.on_every_call_events.push((
        "Page.navigate".into(),
        Event { method: "Page.lifecycleEvent".into(), params: json!({ "frameId": "F", "loaderId": "L", "name": "load" }) },
    ));
    (d, app)
}

/// PeoplesHR's shape: each mode is shown by the link that offers the other.
fn recipe() -> SignInRecipe {
    serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "menu_preferences": {
            "read_closed": true,
            "open": [ { "css": "#userimg" }, { "css": "#prefslink" } ],
            "close": { "css": "#closeprefs" },
            "settings": [ { "name": GROUP, "control": { "css": "#SectionWiseMode" }, "on": false } ]
        },
        "modes": [
            { "name": ADMIN, "shown": { "css": "#offer-ss" }, "switch": { "css": "#offer-admin" } },
            { "name": SS, "shown": { "css": "#offer-admin" }, "switch": { "css": "#offer-ss" } }
        ],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap()
}

fn area(extra: Value) -> ModulePath {
    let mut v = json!({
        "area": AREA, "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave",
        "recorded": "2026-10-21T10:00:00Z"
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// A project folder holding the area, and the route a run makes to it.
fn project(path: ModulePath) -> (tempfile::TempDir, Route) {
    let dir = tempfile::tempdir().unwrap();
    put_path(dir.path(), ORG, PROJECT, path.clone()).unwrap();
    let route = Route::new(&recipe(), path).teaching(dir.path(), ORG, PROJECT);
    (dir, route)
}

fn saved(dir: &tempfile::TempDir) -> ModulePath {
    find_area(&load_nav(dir.path(), ORG, PROJECT).unwrap(), AREA).unwrap().clone()
}

fn file(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(nav_path(dir.path(), ORG, PROJECT)).unwrap()
}

async fn run(d: &mut ScriptedDriver, route: &Route) -> (ActionOutcome, Vec<String>) {
    reach_module_noted(d, route, TripFrom::SignIn, &quick(), "test", Some("admin")).await
}

/// Every save let through the guard was given back before the next.
fn holds_given_back(d: &ScriptedDriver) -> usize {
    assert!(d.holds.chunks(2).all(|c| c == [true, false]), "{:?}", d.holds);
    d.holds.len() / 2
}

fn learned(d: &ScriptedDriver, dir: &tempfile::TempDir, out: &ActionOutcome, side: &str, group: Option<bool>) {
    assert!(out.ok, "{}", out.detail);
    let kept = saved(dir);
    assert_eq!(kept.mode.as_deref(), Some(side), "{kept:?}");
    assert_eq!(kept.preferences.get(GROUP).copied(), group, "{kept:?}");
    holds_given_back(d);
}

#[tokio::test]
async fn a_grouped_area_is_reached_from_a_flat_account_and_learned() {
    let (mut d, app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let before = saved(&dir);
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/flat", "Admin/grouped"]);
    assert!(app.now().group, "the account stays as the area needs it");
    assert_eq!(
        out.detail,
        format!("Go to {AREA} (\"{AREA}\" is on the Admin side with {GROUP} on; saved with the area)")
    );
    let after = saved(&dir);
    let same = ModulePath { mode: None, preferences: Default::default(), ..after };
    assert_eq!(same, before, "nothing else of the area is touched");
    assert_eq!(holds_given_back(&d), 1, "one change of the grouping: {:?}", d.holds);
}

#[tokio::test]
async fn a_flat_area_is_reached_from_a_grouped_account_and_learned() {
    let (mut d, app) = app(world(ADMIN, true, ADMIN, Some(false)));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Admin/grouped", "Admin/flat"]);
    assert!(out.detail.contains("with Group Menu Items off"), "{}", out.detail);
}

#[tokio::test]
async fn an_admin_area_is_reached_from_an_account_left_in_self_service() {
    let (mut d, app) = app(world(SS, false, ADMIN, Some(false)));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Self Service/flat", "Admin/flat"]);
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn a_self_service_area_is_reached_from_an_admin_account() {
    let (mut d, app) = app(world(ADMIN, true, SS, None));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    // No control on Self Service: no grouping is saved for it.
    learned(&d, &dir, &out, SS, None);
    // The grouping was tried the other way, then put back before the switch.
    assert_eq!(app.goes(), ["Admin/grouped", "Admin/flat", "Self Service/grouped"]);
    assert_eq!(out.detail, format!("Go to {AREA} (\"{AREA}\" is on the Self Service side; saved with the area)"));
    assert!(app.now().group);
}

#[tokio::test]
async fn both_wrong_is_found_on_the_other_side_with_the_setting_the_other_way() {
    let (mut d, app) = app(world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Self Service/flat", "Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn the_area_is_taught_once_and_the_next_case_does_not_learn_again() {
    let (mut d, app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    assert!(run(&mut d, &route).await.0.ok);
    let taught = file(&dir);
    // The account is left the other way again, and the next case of the same
    // run still holds the route as it was read before the lesson.
    {
        app.w.lock().unwrap().group = false;
        app.count_again();
    }
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/grouped"], "the recorded grouping is applied before the first go");
    assert_eq!(out.detail, format!("Go to {AREA} ({GROUP} turned on)"));
    assert_eq!(file(&dir), taught);
}

#[tokio::test]
async fn an_area_that_arrives_as_the_account_stands_learns_from_the_first_go() {
    let (mut d, app) = app(world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/grouped"]);
    assert!(d.holds.is_empty(), "nothing was switched: {:?}", d.holds);
}

#[tokio::test]
async fn a_known_area_is_taken_exactly_as_before() {
    let known = area(json!({ "mode": ADMIN, "preferences": { GROUP: false } }));
    let mut reads = Vec::new();
    for teaching in [true, false] {
        // The item is missing: the two goes of any area.
        let (mut d, app) = app(world(ADMIN, false, SS, None));
        let (dir, mut route) = project(known.clone());
        if !teaching {
            route.teach = None;
        }
        let before = file(&dir);
        let (out, _) = run(&mut d, &route).await;
        assert!(out.detail.ends_with(TRIED_TWICE), "{}", out.detail);
        assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"]);
        assert_eq!(file(&dir), before);
        reads.push(d.calls.iter().filter(|(_, p)| p["functionDeclaration"] == CONTROL_STATE_JS).count());
    }
    // No look of its own: the control is read only as every trip reads it.
    assert_eq!(reads[0], reads[1], "{reads:?}");
}

#[tokio::test]
async fn a_known_side_is_switched_to_and_only_the_menu_setting_is_searched() {
    let (mut d, app) = app(world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    // A trip that switches the side tries its clicks where it is, then from a
    // fresh home page: both in the first go.
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn a_known_side_that_is_not_enough_leaves_the_account_as_it_was_found() {
    let mut w = world(SS, false, ADMIN, Some(true));
    w.area_side = "nowhere";
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.detail.ends_with(" The other menu setting was tried too."), "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (SS, false));
}

#[tokio::test]
async fn one_setting_recorded_is_always_applied_and_never_tried_the_other_way() {
    // The recorded grouping is the wrong one, the side is not known.
    let (mut d, app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({ "preferences": { GROUP: false } })));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok);
    assert_eq!(app.goes(), ["Admin/flat", "Self Service/flat"]);
    assert_eq!(saved(&dir).preferences.get(GROUP), Some(&false));
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn no_go_arrives_so_both_are_put_back_and_the_first_failure_is_the_answer() {
    let mut w = world(SS, false, ADMIN, Some(true));
    w.area_side = "nowhere";
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && !out.harness);
    assert_eq!(app.goes(), ["Self Service/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (SS, false), "the account is left as it was found");
    assert!(out.detail.ends_with(" The other side and menu setting were tried too."), "{}", out.detail);
    assert!(out.detail.starts_with(&format!("Could not reach module \"{AREA}\"")), "{}", out.detail);
    assert_eq!(file(&dir), before);
    holds_given_back(&d);

    // Not searched again for this account: today's two goes.
    app.count_again();
    let holds = d.holds.len();
    let (out, _) = run(&mut d, &route).await;
    assert!(out.detail.ends_with(TRIED_TWICE), "{}", out.detail);
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat"]);
    assert_eq!(d.holds.len(), holds, "nothing switched");

    // Another account is searched for.
    app.count_again();
    reach_module_noted(&mut d, &route, TripFrom::SignIn, &quick(), "test", Some("other")).await;
    assert_eq!(app.goes().len(), 3, "{:?}", app.goes());
}

#[tokio::test]
async fn an_account_with_one_side_tries_only_the_menu_setting_and_saves_no_side() {
    let mut w = world(ADMIN, false, ADMIN, Some(true));
    w.two_sides = false;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/grouped"]);
    let kept = saved(&dir);
    assert_eq!((kept.mode, kept.preferences.get(GROUP)), (None, Some(&true)));
    assert_eq!(out.detail, format!("Go to {AREA} (\"{AREA}\" is reached with {GROUP} on; saved with the area)"));
}

#[tokio::test]
async fn a_path_that_ends_elsewhere_is_searched_too_and_teaches_nothing_until_it_arrives() {
    let mut w = world(SS, false, ADMIN, None);
    w.elsewhere = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Self Service/flat", "Admin/flat"]);
}

/// Today's two goes, and nothing switched or saved.
async fn not_searched(w: World, arm: impl FnOnce(&mut ScriptedDriver)) -> (ActionOutcome, Vec<String>) {
    let (mut d, app) = app(w);
    arm(&mut d);
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok);
    assert!(d.holds.is_empty(), "{:?}", d.holds);
    assert_eq!(file(&dir), before);
    (out, app.goes())
}

#[tokio::test]
async fn a_covered_item_is_not_a_wrong_menu() {
    let mut w = world(ADMIN, false, ADMIN, None);
    w.covered = true;
    let (out, goes) = not_searched(w, |_| {}).await;
    assert_eq!(goes, ["Admin/flat", "Admin/flat"]);
    assert!(out.detail.ends_with(TRIED_TWICE), "{}", out.detail);
}

#[tokio::test]
async fn a_signed_out_page_is_not_a_wrong_menu() {
    let mut w = world(ADMIN, false, ADMIN, None);
    w.signed_out = true;
    let (_, goes) = not_searched(w, |_| {}).await;
    assert_eq!(goes, ["Admin/flat", "Admin/flat"]);
}

#[tokio::test]
async fn a_refused_save_tries_nothing_more() {
    let w = world(SS, false, ADMIN, Some(true));
    let (_, goes) = not_searched(w, |d| d.save_blocked = Some("the page tried to save".to_string())).await;
    assert_eq!(goes, ["Self Service/flat", "Self Service/flat"]);
}

#[tokio::test]
async fn a_dead_browser_tries_nothing_more() {
    let mut w = world(SS, false, ADMIN, Some(true));
    w.dies_at_go = 1;
    let (out, goes) = not_searched(w, |_| {}).await;
    assert!(out.harness);
    assert_eq!(goes, ["Self Service/flat"]);
}

#[tokio::test]
async fn a_browser_that_dies_in_a_later_go_is_said_to_have_died() {
    let mut w = world(SS, false, ADMIN, Some(true));
    w.dies_at_go = 2;
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && out.harness, "{}", out.detail);
    assert_eq!(app.goes().len(), 2);
}

#[tokio::test]
async fn a_stop_in_a_later_go_ends_the_search_and_puts_the_account_back() {
    let (mut d, app) = app(world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let stop = Arc::new(AtomicBool::new(false));
    let pressed = stop.clone();
    *app.on_go.lock().unwrap() = Some(Box::new(move |n| {
        if n == 2 {
            pressed.store(true, Ordering::SeqCst);
        }
    }));
    let (out, _) =
        reach_module_noted_stoppable(&mut d, &route, TripFrom::SignIn, &quick(), Some(&stop), "test", Some("admin")).await;
    assert_eq!(out.detail, AFTER_STOP);
    assert_eq!(app.goes(), ["Self Service/flat", "Admin/flat"]);
    assert_eq!((app.now().side, app.now().group), (SS, false));
    assert_eq!(file(&dir), before);
    holds_given_back(&d);
}

#[tokio::test]
async fn an_area_changed_meanwhile_is_not_written() {
    let (mut d, app) = app(world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let root = dir.path().to_path_buf();
    *app.on_go.lock().unwrap() = Some(Box::new(move |_| {
        put_path(&root, ORG, PROJECT, area(json!({ "start": "/elsewhere" }))).unwrap();
    }));
    let (out, _) = run(&mut d, &route).await;
    assert_eq!(out.detail, format!("Go to {AREA}"), "nothing was saved, so nothing is said");
    let kept = saved(&dir);
    assert_eq!((kept.mode, kept.preferences.len()), (None, 0));
}

#[tokio::test]
async fn the_first_of_two_lessons_wins() {
    let (mut d, app) = app(world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let root = dir.path().to_path_buf();
    let theirs = area(json!({ "mode": SS, "preferences": { GROUP: false } }));
    *app.on_go.lock().unwrap() = Some(Box::new(move |_| {
        put_path(&root, ORG, PROJECT, theirs.clone()).unwrap();
    }));
    let (out, _) = run(&mut d, &route).await;
    assert_eq!(out.detail, format!("Go to {AREA}"));
    let kept = saved(&dir);
    assert_eq!((kept.mode.as_deref(), kept.preferences.get(GROUP)), (Some(SS), Some(&false)));
}

#[tokio::test]
async fn every_menu_path_of_the_area_is_tried_in_each_go() {
    let (mut d, app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({
        "clicks": [ { "css": "#nothing" } ],
        "variants": [ { "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave" } ]
    })));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn a_trip_that_is_only_a_check_teaches_nothing() {
    let (mut d, _app) = app(world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let mut notes = Vec::new();
    go_to_module_noted(&mut d, &route, TripFrom::SignIn, &quick(), &mut notes).await.unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(file(&dir), before);
}

/// The file written is the one the route's path was read from: each
/// environment has its own folder, and its own areas file.
#[tokio::test]
async fn a_runs_route_teaches_the_environment_it_was_read_from() {
    let dir = tempfile::tempdir().unwrap();
    v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    put_path(dir.path(), ORG, PROJECT, area(json!({}))).unwrap();
    let route = v2_lib::autorun::runner::discovery_area_route(dir.path(), ORG, PROJECT, Some(AREA)).unwrap();
    let at = route.teach.clone().expect("a run's route teaches");
    assert_eq!((at.root.as_path(), at.org.as_str(), at.project.as_str()), (dir.path(), ORG, PROJECT));
    let (mut d, _app) = app(world(ADMIN, true, ADMIN, Some(true)));
    assert!(run(&mut d, &route).await.0.ok);
    assert_eq!(saved(&dir).mode.as_deref(), Some(ADMIN));
}
