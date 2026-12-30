//! An area recorded without its side (Admin, Self Service) or its menu shape
//! learns both from a trip that arrives (`autorun::area_learning`).
//!
//! The fake behaves as the application does: every menu item loads inside the
//! home page, so the address is the home path before and after a trip (a
//! variant with real addresses is kept); the menu is drawn closed on every
//! load and `after_sign_in` opens it; the side is kept on the server; the top
//! bar's link offers the OTHER side, to an account that may not use it too,
//! which is only sent back; the Group Menu Items control is in the page on the
//! Admin side only and a change saves and reloads the home page; and a menu of
//! the wrong shape lacks the item.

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
use v2_lib::autorun::lease::Held;
use v2_lib::autorun::CaseScript;
use v2_lib::browser::actions::{ActionOutcome, HIGHLIGHT_JS};
use v2_lib::browser::cdp::{CdpError, Event};
use v2_lib::browser::input::{FOCUS_JS, HAS_FOCUS_JS, PROBE_JS, SHOWN_JS};
use v2_lib::browser::locator::VISIBLE_JS;
use v2_lib::browser::net_record::NetQuiet;
use v2_lib::browser::timing::Timing;
use v2_lib::autorun::area_memory::remembered_for;
use v2_lib::cache::keys::{AREA_SEARCH_SHORT_TTL, AREA_SEARCH_TTL};

const ORG: &str = "acme";
const PROJECT: &str = "Web";
const GROUP: &str = "Group Menu Items";
const ADMIN: &str = "Admin";
const SS: &str = "Self Service";
const AREA: &str = "Leave Requests";
const HOME: &str = "/home/index";
/// A second setting, for the recipe of `two_settings`.
const SECOND: &str = "Compact Menu";

/// The application, and where the area really is in it.
#[derive(Debug, Clone)]
struct World {
    side: &'static str,
    group: bool,
    /// The account may use both sides.
    two_sides: bool,
    /// The link to the other side is shown to an account that may not use it.
    link_for_all: bool,
    /// The items move the address; without it every item loads in the home
    /// page.
    real: bool,
    /// The menu is open: `after_sign_in` opens it on every load.
    menu: bool,
    /// The second setting, and what the area's menu needs of it.
    second: bool,
    area_second: Option<bool>,
    /// How many more changes of the side and of the grouping are taken.
    side_changes_left: usize,
    group_changes_left: usize,
    died: bool,
    loads_after_death: usize,
    /// The account lacks the right to the item on the area's side: the menu
    /// is built without it.
    no_right: bool,
    /// The other side has an item of the same name, leading elsewhere.
    other_has_item: bool,
    /// The menu is slow: the item is not there for this many goes.
    slow_goes: usize,
    /// The browser dies as the switch of sides is clicked.
    dies_on_switch: bool,
    /// The old page stays this long after the switch is clicked.
    linger: std::time::Duration,
    switching: Option<std::time::Instant>,
    /// The grouping control does not say whether it is on.
    unreadable: bool,
    /// The address cannot be read until the item is clicked.
    address_unread: bool,
    /// Neither side's page has the grouping control for this account.
    no_control: bool,
    /// The switches, counted from 1, after which one look is too slow to
    /// answer.
    slow_switches: Vec<usize>,
    switches: usize,
    slow_look: bool,
    /// The side link is not found for this many looks: a slow page.
    late_link: usize,
    /// A pop-up on the Admin side that will not close.
    popup: bool,
    /// Its close button takes it away.
    popup_closes: bool,
    /// Every element clicked, by its css.
    clicked: Vec<String>,
    /// The home page's late content is there.
    content: bool,
    /// Pressed as the side is switched back the second time.
    stop_at_second_switch: Option<Arc<AtomicBool>>,
    offers_clicked: usize,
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

impl World {
    fn right(&self) -> bool {
        self.side == self.area_side
            && self.area_group.map_or(true, |g| g == self.group)
            && self.area_second.map_or(true, |g| g == self.second)
    }
    /// A new document: the menu closed, on the home page.
    fn reload(&mut self) {
        (self.menu, self.fresh, self.dialog, self.path) = (false, true, false, HOME.to_string());
    }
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
        (w.goes, w.fresh, w.path, w.menu) = (vec![], true, HOME.to_string(), true);
    }
}

fn world(side: &'static str, group: bool, area_side: &'static str, area_group: Option<bool>) -> World {
    World {
        side,
        group,
        two_sides: true,
        path: HOME.to_string(),
        link_for_all: true,
        real: false,
        menu: true,
        second: false,
        area_second: None,
        side_changes_left: usize::MAX,
        group_changes_left: usize::MAX,
        died: false,
        loads_after_death: 0,
        no_right: false,
        other_has_item: false,
        slow_goes: 0,
        dies_on_switch: false,
        linger: std::time::Duration::ZERO,
        switching: None,
        unreadable: false,
        address_unread: false,
        no_control: false,
        slow_switches: vec![],
        switches: 0,
        slow_look: false,
        late_link: 0,
        popup: false,
        popup_closes: false,
        clicked: vec![],
        content: false,
        stop_at_second_switch: None,
        offers_clicked: 0,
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

/// The same application with a page of its own for each screen.
fn real(mut w: World) -> World {
    w.real = true;
    w
}

fn real_world(side: &'static str, group: bool, area_side: &'static str, area_group: Option<bool>) -> World {
    real(world(side, group, area_side, area_group))
}

fn said(side: &str, group: bool) -> String {
    format!("{side}/{}", if group { "grouped" } else { "flat" })
}

fn app(world: World) -> (ScriptedDriver, App) {
    let app = App { w: Arc::new(Mutex::new(world)), on_go: Arc::new(Mutex::new(None)), loads: Arc::default() };
    let it = app.clone();
    let mut sentinels: std::collections::HashSet<String> = Default::default();
    let mut probed = String::new();
    let mut last_css = String::new();
    let mut d = ScriptedDriver::new(move |method, params| {
        {
            let mut w = it.w.lock().unwrap();
            if w.died {
                if method == "Page.navigate" {
                    w.loads_after_death += 1;
                }
                return Err(CdpError::Closed);
            }
            if w.switching.is_some_and(|at| at.elapsed() >= w.linger) {
                w.switching = None;
                w.side = if w.side == ADMIN { SS } else { ADMIN };
                w.reload();
                sentinels.clear();
            }
        }
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let object = params["objectId"].as_str().unwrap_or("").to_string();
        Ok(match method {
            "Page.navigate" => {
                sentinels.clear();
                *it.loads.lock().unwrap() += 1;
                let mut w = it.w.lock().unwrap();
                if w.died {
                    w.loads_after_death += 1;
                }
                w.reload();
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                let w = it.w.lock().unwrap();
                if w.address_unread && w.path == HOME {
                    json!({ "result": { "value": null } })
                } else {
                    json!({ "result": { "value": format!("https://hr.example.internal{}", w.path) } })
                }
            }
            "Runtime.evaluate" if params["expression"].as_str().is_some_and(|e| e.ends_with(" = true")) => {
                sentinels.insert(params["expression"].as_str().unwrap().trim_end_matches(" = true").to_string());
                json!({ "result": { "value": true } })
            }
            "Runtime.evaluate" if params["expression"].as_str().is_some_and(|e| e.ends_with(" === true")) => {
                let name = params["expression"].as_str().unwrap().trim_end_matches(" === true");
                json!({ "result": { "value": sentinels.contains(name) } })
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
                let w = it.w.lock().unwrap();
                let on = if object == "css:#Second" { w.second } else { w.group };
                json!({ "result": { "value": if w.unreadable { Value::Null } else { json!(on) } } })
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
                if last_css.starts_with("#offer") && std::mem::take(&mut it.w.lock().unwrap().slow_look) {
                    return Err(CdpError::Timeout { what: "a slow look".into(), ms: 1 });
                }
                let there = {
                    let mut w = it.w.lock().unwrap();
                    if last_css == "#leave" && w.fresh {
                        w.fresh = false;
                        let go = said(w.side, w.group);
                        w.goes.push(go);
                        new_go = Some(w.goes.len());
                    }
                    if last_css.starts_with("#offer") && w.late_link > 0 {
                        w.late_link -= 1;
                        last_css = "#nothing".into();
                    }
                    match last_css.as_str() {
                        "#popup" | "#popup-x" => w.popup && w.side == ADMIN,
                        "#leave" if w.dies_at_go != 0 && w.goes.len() >= w.dies_at_go => {
                            w.died = true;
                            return Err(CdpError::Closed);
                        }
                        "#leave" => {
                            let slow = w.goes.len() <= w.slow_goes;
                            let here = if w.side == w.area_side { w.right() && !w.no_right } else { w.other_has_item };
                            !w.signed_out && w.menu && !slow && (here || w.elsewhere)
                        }
                        "#content" => w.content,
                        "#menu-closed" => !w.menu,
                        "#marker" => !w.signed_out,
                        // The link offers the other side.
                        "#offer-ss" => w.side == ADMIN && (w.two_sides || w.link_for_all),
                        "#offer-admin" => w.side == SS && (w.two_sides || w.link_for_all),
                        "#SectionWiseMode" | "#Second" => w.side == ADMIN && !w.no_control,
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
                if probed.starts_with("css:#offer") {
                    w.offers_clicked += 1;
                    if let Some(stop) = w.stop_at_second_switch.as_ref().filter(|_| w.offers_clicked == 2) {
                        stop.store(true, Ordering::SeqCst);
                    }
                }
                w.clicked.push(probed.trim_start_matches("css:").to_string());
                if probed == "css:#popup-x" && w.popup_closes {
                    w.popup = false;
                }
                match probed.as_str() {
                    "css:#prefslink" => w.dialog = true,
                    "css:#closeprefs" => w.dialog = false,
                    "css:#menu-toggle" => w.menu = true,
                    "css:#SectionWiseMode" if w.group_changes_left > 0 => {
                        w.group_changes_left -= 1;
                        w.group = !w.group;
                        w.reload();
                        sentinels.clear();
                    }
                    "css:#Second" => {
                        w.second = !w.second;
                        w.reload();
                        sentinels.clear();
                    }
                    "css:#offer-admin" | "css:#offer-ss" if w.dies_on_switch => w.died = true,
                    "css:#offer-admin" | "css:#offer-ss" if !w.slow_switches.is_empty() => {
                        w.switches += 1;
                        w.slow_look = w.slow_switches.contains(&w.switches);
                        w.switching = Some(std::time::Instant::now());
                    }
                    "css:#offer-admin" | "css:#offer-ss" if !w.linger.is_zero() => {
                        w.switching = Some(std::time::Instant::now());
                    }
                    "css:#offer-admin" | "css:#offer-ss" => {
                        // An account with one side is only sent back.
                        if w.two_sides && w.side_changes_left > 0 {
                            w.side_changes_left -= 1;
                            w.side = if probed == "css:#offer-admin" { ADMIN } else { SS };
                        }
                        w.reload();
                        sentinels.clear();
                    }
                    "css:#leave" if w.real => {
                        let right = w.right() && !w.no_right;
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
        "start_url": "https://hr.example.internal/home/index",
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
        "signed_in": { "css": "#marker" },
        "after_sign_in": [
            { "kind": "when_visible", "selector": { "css": "#menu-closed" }, "within_ms": 100,
              "then": [ { "kind": "click", "selector": { "css": "#menu-toggle" } } ] }
        ]
    }))
    .unwrap()
}

/// The area as it was recorded in October: a starting page and no side.
fn area(extra: Value) -> ModulePath {
    let mut v = json!({
        "area": AREA, "module": "Leave", "clicks": [ { "css": "#leave" } ], "arrived": HOME, "start": HOME,
        "recorded": "2026-10-21T10:00:00Z"
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// The area of the application with real addresses.
fn real_area(extra: Value) -> ModulePath {
    let mut v = json!({ "arrived": "/hr/leave", "start": "" });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    area(v)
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
    let (mut d, app) = app(real_world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let before = saved(&dir);
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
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
    let (mut d, app) = app(real_world(ADMIN, true, ADMIN, Some(false)));
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Admin/grouped", "Admin/grouped", "Admin/flat"]);
    assert!(out.detail.contains("with Group Menu Items off"), "{}", out.detail);
}

#[tokio::test]
async fn an_admin_area_is_reached_from_an_account_left_in_self_service() {
    let (mut d, app) = app(real_world(SS, false, ADMIN, Some(false)));
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat"]);
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn a_self_service_area_is_reached_from_an_admin_account() {
    let (mut d, app) = app(real_world(ADMIN, true, SS, None));
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    // No control on Self Service: no grouping is saved for it.
    learned(&d, &dir, &out, SS, None);
    // The grouping was tried the other way, then put back before the switch.
    assert_eq!(app.goes(), ["Admin/grouped", "Admin/grouped", "Admin/flat", "Self Service/grouped"]);
    assert!(out.detail.contains("is on the Self Service side; saved with the area"), "{}", out.detail);
    assert!(out.detail.contains(&found_on(SS, ADMIN)), "{}", out.detail);
    assert!(app.now().group);
}

#[tokio::test]
async fn both_wrong_is_found_on_the_other_side_with_the_setting_the_other_way() {
    let (mut d, app) = app(real_world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn the_area_is_taught_once_and_the_next_case_does_not_learn_again() {
    let (mut d, app) = app(real_world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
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
    let (mut d, app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/grouped"]);
    assert!(d.holds.is_empty(), "nothing was switched: {:?}", d.holds);
}

#[tokio::test]
async fn a_known_area_is_taken_exactly_as_before() {
    let known = real_area(json!({ "mode": ADMIN, "preferences": { GROUP: false } }));
    let mut reads = Vec::new();
    for teaching in [true, false] {
        // The item is missing: the two goes of any area.
        let (mut d, app) = app(real_world(ADMIN, false, SS, None));
        let (dir, mut route) = project(known.clone());
        if !teaching {
            route.teach = None;
        }
        let before = file(&dir);
        let (out, _) = run(&mut d, &route).await;
        let ends = format!("{TRIED_TWICE} It was opened on the Admin side with {GROUP} off, as saved with the area. {RECORD_AGAIN}");
        assert!(out.detail.ends_with(&ends), "{}", out.detail);
        assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"]);
        assert_eq!(file(&dir), before);
        reads.push(d.calls.iter().filter(|(_, p)| p["functionDeclaration"] == CONTROL_STATE_JS).count());
    }
    // No look of its own: the control is read only as every trip reads it.
    assert_eq!(reads[0], reads[1], "{reads:?}");
}

#[tokio::test]
async fn a_known_side_is_switched_to_and_only_the_menu_setting_is_searched() {
    let (mut d, app) = app(real_world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    // The switch is followed by a load that opens the menu: one walk a go.
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn a_known_side_that_is_not_enough_leaves_the_account_as_it_was_found() {
    let mut w = real_world(SS, false, ADMIN, Some(true));
    w.area_side = "nowhere";
    let (mut d, app) = app(w);
    let (_dir, route) = project(real_area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    let said = " The other menu setting was tried too. It was opened on the Admin side, as saved with the area.";
    assert!(out.detail.contains(said), "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (SS, false));
}

#[tokio::test]
async fn one_setting_recorded_is_always_applied_and_never_tried_the_other_way() {
    // The recorded grouping is the wrong one: the side is the one with the
    // control, so no other is searched.
    let (mut d, app) = app(real_world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({ "preferences": { GROUP: false } })));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"]);
    assert_eq!(saved(&dir).preferences.get(GROUP), Some(&false));
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn no_go_arrives_so_both_are_put_back_and_the_first_failure_is_the_answer() {
    let mut w = real_world(SS, false, ADMIN, Some(true));
    w.area_side = "nowhere";
    let (mut d, app) = app(w);
    let (dir, route) = project(real_area(json!({})));
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && !out.harness);
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (SS, false), "the account is left as it was found");
    assert!(out.detail.ends_with(" The other side and menu setting were tried too."), "{}", out.detail);
    assert!(out.detail.starts_with(&format!("Could not reach module \"{AREA}\"")), "{}", out.detail);
    assert_eq!(file(&dir), before);
    holds_given_back(&d);

    assert_eq!(remembered_for(&route, "admin"), Some(AREA_SEARCH_TTL));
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
    assert_eq!(app.goes().len(), 4, "{:?}", app.goes());
}

#[tokio::test]
async fn an_account_with_one_side_tries_only_the_menu_setting_and_saves_no_side() {
    let mut w = real_world(ADMIN, false, ADMIN, Some(true));
    (w.two_sides, w.link_for_all) = (false, false);
    let (mut d, app) = app(w);
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    let kept = saved(&dir);
    assert_eq!((kept.mode, kept.preferences.get(GROUP)), (None, Some(&true)));
    assert_eq!(out.detail, format!("Go to {AREA} (\"{AREA}\" is reached with {GROUP} on; saved with the area; {SIDE_UNREAD})"));
}

#[tokio::test]
async fn a_path_that_ends_elsewhere_is_searched_too_and_teaches_nothing_until_it_arrives() {
    let mut w = real_world(SS, false, ADMIN, None);
    w.elsewhere = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(real_area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(false));
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat"]);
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
    let (out, goes) = not_searched(w, |_| {}).await;
    assert_eq!(goes, ["Admin/flat"], "{}", out.detail);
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
    w.dies_at_go = 3;
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && out.harness, "{}", out.detail);
    assert_eq!(app.goes().len(), 3);
}

#[tokio::test]
async fn a_stop_in_a_later_go_ends_the_search_and_puts_the_account_back() {
    let (mut d, app) = app(real_world(SS, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let before = file(&dir);
    let stop = Arc::new(AtomicBool::new(false));
    let pressed = stop.clone();
    *app.on_go.lock().unwrap() = Some(Box::new(move |n| {
        if n == 3 {
            pressed.store(true, Ordering::SeqCst);
        }
    }));
    let (out, _) =
        reach_module_noted_stoppable(&mut d, &route, TripFrom::SignIn, &quick(), Some(&stop), "test", Some("admin")).await;
    assert_eq!(out.detail, AFTER_STOP);
    assert_eq!(remembered_for(&route, "admin"), None);
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat"]);
    assert_eq!((app.now().side, app.now().group), (SS, false));
    assert_eq!(file(&dir), before);
    holds_given_back(&d);
}

#[tokio::test]
async fn an_area_changed_meanwhile_is_not_written() {
    let (mut d, app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let root = dir.path().to_path_buf();
    *app.on_go.lock().unwrap() = Some(Box::new(move |_| {
        put_path(&root, ORG, PROJECT, real_area(json!({ "start": "/elsewhere" }))).unwrap();
    }));
    let (out, _) = run(&mut d, &route).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(ADMIN)), "nothing was saved");
    let kept = saved(&dir);
    assert_eq!((kept.mode, kept.preferences.len()), (None, 0));
}

#[tokio::test]
async fn the_first_of_two_lessons_wins() {
    let (mut d, app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
    let root = dir.path().to_path_buf();
    let theirs = real_area(json!({ "mode": SS, "preferences": { GROUP: false } }));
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
    let (mut d, app) = app(real_world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({
        "clicks": [ { "css": "#nothing" } ],
        "variants": [ { "clicks": [ { "css": "#leave" } ], "arrived": "/hr/leave" } ]
    })));
    let (out, _) = run(&mut d, &route).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
}

#[tokio::test]
async fn a_trip_that_is_only_a_check_teaches_nothing() {
    let (mut d, _app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    let (dir, route) = project(real_area(json!({})));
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
    put_path(dir.path(), ORG, PROJECT, real_area(json!({}))).unwrap();
    let route = v2_lib::autorun::runner::discovery_area_route(dir.path(), ORG, PROJECT, Some(AREA)).unwrap();
    let at = route.teach.clone().expect("a run's route teaches");
    assert_eq!((at.root.as_path(), at.org.as_str(), at.project.as_str()), (dir.path(), ORG, PROJECT));
    let (mut d, _app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    assert!(run(&mut d, &route).await.0.ok);
    assert_eq!(saved(&dir).mode.as_deref(), Some(ADMIN));
}

// The application as it is: the address proves nothing.

/// What the area learned, side and grouping.
fn kept(dir: &tempfile::TempDir) -> (Option<String>, Option<bool>) {
    let path = saved(dir);
    (path.mode, path.preferences.get(GROUP).copied())
}

#[tokio::test]
async fn an_item_on_both_sides_that_opens_on_the_wrong_one_teaches_nothing() {
    let mut w = world(SS, false, ADMIN, None);
    w.elsewhere = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(SS)));
    assert_eq!(app.goes(), ["Self Service/flat"]);
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn the_grouping_is_proven_alone() {
    let (mut d, app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    // The control is on the Admin side only, so that is the area's side.
    assert_eq!(kept(&dir), (Some(ADMIN.to_string()), Some(true)));
    assert_eq!(out.detail, format!("Go to {AREA} (\"{AREA}\" is on the Admin side with {GROUP} on; saved with the area)"));
}

#[tokio::test]
async fn both_are_proven_by_the_first_two_goes_against_the_third() {
    for start in [json!({}), json!({ "start": "" })] {
        let (mut d, app) = app(world(SS, false, ADMIN, Some(true)));
        let (dir, route) = project(area(start));
        let (out, _) = run(&mut d, &route).await;
        assert!(out.ok, "{}", out.detail);
        assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat", "Admin/grouped"]);
        assert_eq!(kept(&dir), (Some(ADMIN.to_string()), Some(true)));
        holds_given_back(&d);
    }
}

fn two_settings() -> SignInRecipe {
    let mut v = serde_json::to_value(recipe()).unwrap();
    v["menu_preferences"]["settings"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": SECOND, "control": { "css": "#Second" }, "on": false }));
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn a_go_that_differs_in_two_values_proves_neither_and_says_what_was_switched() {
    let mut w = world(ADMIN, false, ADMIN, Some(true));
    w.area_second = Some(true);
    let (mut d, app) = app(w);
    let (dir, mut route) = project(area(json!({})));
    route = Route::new(&two_settings(), route.path).teaching(dir.path(), ORG, PROJECT);
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes().len(), 3, "{:?}", app.goes());
    assert_eq!(file(&dir), before);
    let switched = format!("for this trip {SECOND} was turned on and {GROUP} was turned on");
    assert!(out.detail.contains(&switched) && out.detail.contains(&no_side_saved(ADMIN)), "{}", out.detail);
}

// The menu is closed on every load.

#[tokio::test]
async fn a_recorded_side_is_switched_to_and_the_first_go_finds_the_menu_open() {
    for start in [json!({ "mode": ADMIN }), json!({ "mode": ADMIN, "start": "" })] {
        let (mut d, app) = app(world(SS, false, ADMIN, None));
        let (dir, route) = project(area(start));
        let (out, _) = run(&mut d, &route).await;
        assert_eq!(out.detail, format!("Go to {AREA} (switched from {SS} to {ADMIN} mode)"));
        assert_eq!(app.goes(), ["Admin/flat"]);
        drop(dir);
    }
}

// An account that may not use the other side.

const RECORD_AGAIN: &str = "If that is wrong, record the area again.";

fn slow() -> Timing {
    Timing { nav_ms: 10_000, ..quick() }
}

#[tokio::test]
async fn a_refused_switch_is_said_at_once() {
    let mut w = world(SS, false, ADMIN, None);
    w.two_sides = false;
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let began = std::time::Instant::now();
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    assert!(!out.ok && !out.harness);
    assert!(began.elapsed().as_secs() < 8, "{:?}", began.elapsed());
    let sentence = format!("This account could not be switched to the {ADMIN} side, which is saved with the area. It may have no access to that side.");
    assert!(out.detail.ends_with(&sentence), "{}", out.detail);
    assert!(!out.detail.contains(RECORD_AGAIN), "{}", out.detail);
    holds_given_back(&d);
}

#[tokio::test]
async fn a_refused_switch_in_a_search_means_one_side() {
    let mut w = world(ADMIN, false, ADMIN, Some(true));
    w.two_sides = false;
    w.area_side = "nowhere";
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    assert!(!out.ok);
    assert!(out.detail.ends_with(" The other menu setting was tried too."), "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (ADMIN, false));
    assert_eq!(d.holds.iter().filter(|h| **h).count(), 3, "grouping there and back, one switch: {:?}", d.holds);
    // Remembered: not searched again.
    app.count_again();
    let holds = d.holds.len();
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    assert!(out.detail.ends_with(TRIED_TWICE), "{}", out.detail);
    assert_eq!(d.holds.len(), holds);
    drop(dir);
}

// What was used is said.

#[tokio::test]
async fn a_failed_trip_says_what_was_recorded_and_used() {
    let cases = [
        (json!({ "mode": ADMIN, "preferences": { GROUP: false } }), "on the Admin side with Group Menu Items off"),
        (json!({ "mode": ADMIN }), "on the Admin side"),
        (json!({ "preferences": { GROUP: false } }), "with Group Menu Items off"),
    ];
    for (recorded, used) in cases {
        let (mut d, _app) = app(world(ADMIN, false, "nowhere", None));
        let (_dir, route) = project(area(recorded));
        let (out, _) = run(&mut d, &route).await;
        let sentence = format!("It was opened {used}, as saved with the area. {RECORD_AGAIN}");
        assert!(out.detail.ends_with(&sentence), "{}", out.detail);
        assert_eq!(out.detail.matches(RECORD_AGAIN).count(), 1, "{}", out.detail);
    }
}

#[tokio::test]
async fn a_dead_browser_or_a_signed_out_page_says_nothing_of_the_area() {
    for (dies, signed_out) in [(1, false), (0, true)] {
        let mut w = world(ADMIN, false, ADMIN, None);
        (w.dies_at_go, w.signed_out) = (dies, signed_out);
        let (mut d, _app) = app(w);
        let (_dir, route) = project(area(json!({ "mode": ADMIN })));
        let (out, _) = run(&mut d, &route).await;
        assert!(!out.ok && !out.detail.contains(RECORD_AGAIN), "{}", out.detail);
    }
}

// Limits and memory.

#[tokio::test]
async fn no_new_go_starts_after_the_time_limit() {
    let (mut d, app) = app(world(ADMIN, false, "nowhere", None));
    let (_dir, mut route) = project(area(json!({})));
    route.teach.as_mut().unwrap().search_for = std::time::Duration::from_millis(300);
    let timing = Timing { action_ms: 600, ..quick() };
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &timing, "test", Some("admin")).await;
    assert!(!out.ok);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped"]);
    assert_eq!((app.now().side, app.now().group), (ADMIN, false), "put back past the limit");
}

/// The wait for the page's requests around a switch of sides is not searching:
/// a slow page does not use up the search's time.
#[tokio::test]
async fn waiting_out_a_slow_switch_does_not_cut_the_search_short() {
    let (mut d, app) = app(real_world(SS, false, ADMIN, Some(true)));
    let w = app.w.clone();
    let until = std::sync::OnceLock::new();
    // Busy for longer than the whole search is given, from the switch's click.
    d.quiet = Some(Arc::new(move || {
        let clicked = w.lock().unwrap().offers_clicked > 0;
        let busy = clicked && std::time::Instant::now() < *until.get_or_init(|| std::time::Instant::now() + std::time::Duration::from_millis(2_500));
        NetQuiet { in_flight: usize::from(busy), since_change: None }
    }));
    let (dir, mut route) = project(real_area(json!({})));
    route.teach.as_mut().unwrap().search_for = std::time::Duration::from_millis(2_000);
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    learned(&d, &dir, &out, ADMIN, Some(true));
    assert_eq!(app.goes().last().map(String::as_str), Some("Admin/grouped"));
}

#[tokio::test]
async fn a_covered_item_in_a_search_is_remembered_and_a_changed_area_is_searched_again() {
    let (mut d, app) = app(world(ADMIN, false, "nowhere", None));
    let (dir, route) = project(area(json!({})));
    let w = app.w.clone();
    *app.on_go.lock().unwrap() = Some(Box::new(move |n| {
        if n == 3 {
            w.lock().unwrap().covered = true;
            w.lock().unwrap().area_side = ADMIN;
        }
    }));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok);
    assert_eq!(app.goes().len(), 3, "{:?}", app.goes());
    assert_eq!(remembered_for(&route, "admin"), Some(AREA_SEARCH_SHORT_TTL));
    *app.on_go.lock().unwrap() = None;
    {
        let mut w = app.w.lock().unwrap();
        (w.covered, w.area_side) = (false, "nowhere");
    }
    app.count_again();
    run(&mut d, &route).await;
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"], "an early end is remembered");

    // The area recorded again is another search.
    let other_menu = json!({ "variants": [ { "clicks": [ { "css": "#nothing" } ], "arrived": HOME } ] });
    put_path(dir.path(), ORG, PROJECT, area(other_menu)).unwrap();
    let route = Route::new(&recipe(), saved(&dir)).teaching(dir.path(), ORG, PROJECT);
    app.count_again();
    run(&mut d, &route).await;
    assert_eq!(app.goes().len(), 4, "{:?}", app.goes());
}

// Putting the account back.

#[tokio::test]
async fn a_dead_browser_is_not_reloaded_and_what_could_not_be_put_back_is_said() {
    let mut w = world(SS, false, ADMIN, Some(true));
    w.dies_at_go = 3;
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && out.harness, "{}", out.detail);
    assert_eq!(app.now().loads_after_death, 0);
    assert!(out.detail.contains("The account could not be put back to the Self Service side."), "{}", out.detail);
}

#[tokio::test]
async fn a_setting_that_will_not_go_back_is_said() {
    let mut w = world(ADMIN, false, "nowhere", None);
    w.two_sides = false;
    w.link_for_all = false;
    w.group_changes_left = 1;
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.detail.contains("Group Menu Items could not be put back to off for this account."), "{}", out.detail);
}

#[tokio::test]
async fn an_area_file_that_lost_an_area_on_loading_is_not_written() {
    let (mut d, _app) = app(world(ADMIN, false, ADMIN, Some(true)));
    let (dir, route) = project(area(json!({})));
    let mut json: Value = serde_json::from_str(&file(&dir)).unwrap();
    let mut twin = json["modules"][0].clone();
    twin["area"] = json!(AREA.to_uppercase());
    json["modules"].as_array_mut().unwrap().push(twin);
    std::fs::write(nav_path(dir.path(), ORG, PROJECT), json.to_string()).unwrap();
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(file(&dir), before);
}

// A menu item may be missing for other reasons than a wrong menu.

fn found_on(side: &str, missed: &str) -> String {
    format!("\"{AREA}\" was opened on the {side} side: its menu item was not found on the {missed} side. If this is the wrong screen, record the area again.")
}

/// The account has no right to the item; the other side has one of the name.
fn without_the_right() -> World {
    let mut w = world(ADMIN, false, ADMIN, None);
    (w.no_right, w.other_has_item) = (true, true);
    w
}

async fn run_as(d: &mut ScriptedDriver, route: &Route, account: Option<&str>) -> ActionOutcome {
    reach_module_noted(d, route, TripFrom::SignIn, &quick(), "test", account).await.0
}

/// The account back on `side`, its goes counted alone.
fn again(app: &App, side: &'static str) {
    app.w.lock().unwrap().side = side;
    app.count_again();
}

#[tokio::test]
async fn a_slow_menu_is_healed_by_the_repeat_and_nothing_is_changed() {
    let mut w = world(ADMIN, false, ADMIN, None);
    (w.slow_goes, w.other_has_item) = (1, true);
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(ADMIN)));
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"]);
    assert!(d.holds.is_empty(), "{:?}", d.holds);
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn home_content_that_never_came_leads_to_no_other_menu() {
    let mut w = world(ADMIN, false, ADMIN, None);
    (w.slow_goes, w.other_has_item) = (9, true);
    let (mut d, app) = app(w);
    let (dir, mut route) = project(area(json!({})));
    let mut slow = serde_json::to_value(recipe()).unwrap();
    slow["home_ready"] = json!({ "shown": { "css": "#content" }, "within_ms": 100 });
    let slow: SignInRecipe = serde_json::from_value(slow).unwrap();
    route = Route::new(&slow, route.path).teaching(dir.path(), ORG, PROJECT);
    let before = file(&dir);
    let (out, _) = run(&mut d, &route).await;
    assert!(out.detail.ends_with(TRIED_TWICE), "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat"]);
    assert!(d.holds.is_empty(), "{:?}", d.holds);
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn a_side_found_by_one_account_is_kept_for_it_and_said_on_the_passing_case() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    let out = run_as(&mut d, &route, Some("admin")).await;
    assert!(out.ok, "{}", out.detail);
    assert!(out.detail.contains(&found_on(SS, ADMIN)), "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat", "Admin/flat", "Admin/grouped", "Self Service/flat"]);
    assert_eq!(file(&dir), before, "one account proves nothing for the others");

    // Its next trip goes straight there, with no search.
    again(&app, ADMIN);
    let out = run_as(&mut d, &route, Some("admin")).await;
    assert!(out.ok && out.detail.contains(&found_on(SS, ADMIN)), "{}", out.detail);
    assert_eq!(app.goes(), ["Self Service/flat"]);
    assert_eq!(file(&dir), before, "the same account twice is one account");

    // Another account is not sent there.
    again(&app, ADMIN);
    app.w.lock().unwrap().no_right = false;
    let out = run_as(&mut d, &route, Some("other")).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(ADMIN)));
    assert_eq!(app.goes(), ["Admin/flat"]);
}

#[tokio::test]
async fn a_second_account_that_proves_the_same_side_saves_it() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    again(&app, ADMIN);
    let out = run_as(&mut d, &route, Some("second")).await;
    assert!(out.detail.contains("is on the Self Service side; saved with the area"), "{}", out.detail);
    assert!(out.detail.contains(&found_on(SS, ADMIN)), "{}", out.detail);
    assert_eq!(kept(&dir), (Some(SS.to_string()), None));
    again(&app, SS);
    assert_eq!(run_as(&mut d, &route, Some("third")).await.detail, format!("Go to {AREA}"));
}

#[tokio::test]
async fn accounts_that_prove_opposite_sides_save_nothing() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    // This one has the right, and is left in Self Service: it proves Admin.
    {
        let mut w = app.w.lock().unwrap();
        (w.no_right, w.other_has_item) = (false, false);
    }
    again(&app, SS);
    let out = run_as(&mut d, &route, Some("second")).await;
    assert!(out.ok && out.detail.contains(&found_on(ADMIN, SS)), "{}", out.detail);
    assert_eq!(file(&dir), before);
    // A third agreeing with the first changes nothing.
    {
        let mut w = app.w.lock().unwrap();
        (w.no_right, w.other_has_item) = (true, true);
    }
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, Some("third")).await.ok);
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn a_trip_with_no_account_known_keeps_nothing() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    assert!(run_as(&mut d, &route, None).await.ok);
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, None).await.ok);
    assert_eq!(app.goes().len(), 4, "searched again: {:?}", app.goes());
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn a_remembered_side_with_no_side_link_claims_no_side_for_the_area() {
    let (mut d, app) = app(without_the_right());
    let (_dir, route) = project(area(json!({})));
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    // The side link is gone, so which side is open cannot be read.
    again(&app, SS);
    {
        let mut w = app.w.lock().unwrap();
        (w.two_sides, w.link_for_all) = (false, false);
    }
    let (out, notes) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    let of_the_side: Vec<&String> = notes.iter().filter(|n| n.contains("side")).collect();
    assert_eq!(of_the_side, [SIDE_UNREAD], "{notes:?}");
}

#[tokio::test]
async fn a_remembered_side_that_fails_is_forgotten_and_searched_as_usual() {
    let (mut d, app) = app(without_the_right());
    let (_dir, route) = project(area(json!({})));
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    // The right is given back, and the other side's item is gone.
    {
        let mut w = app.w.lock().unwrap();
        (w.no_right, w.other_has_item) = (false, false);
    }
    again(&app, ADMIN);
    let out = run_as(&mut d, &route, Some("admin")).await;
    assert!(out.ok && out.detail.contains(&found_on(ADMIN, SS)), "{}", out.detail);
    assert_eq!(app.goes()[..2], ["Self Service/flat", "Self Service/flat"]);
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn a_setting_that_cannot_be_read_proves_no_side() {
    let mut w = without_the_right();
    w.unreadable = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, Some("second")).await.ok);
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    assert!(app.goes().len() > 1, "nothing was kept: {:?}", app.goes());
    assert_eq!(file(&dir), before);
}

// A recorded setting says which side.

#[tokio::test]
async fn a_recorded_setting_takes_the_trip_to_the_side_with_its_control() {
    let mut w = world(SS, false, ADMIN, Some(false));
    w.other_has_item = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({ "preferences": { GROUP: false } })));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat"]);
    assert_eq!(kept(&dir), (Some(ADMIN.to_string()), Some(false)));
}

// A browser that dies while the side is switched.

#[tokio::test]
async fn a_browser_that_dies_during_a_switch_is_a_dead_browser() {
    let mut w = world(SS, false, ADMIN, None);
    w.dies_on_switch = true;
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && out.harness, "{}", out.detail);
    assert_eq!(app.now().loads_after_death, 0);
}

#[tokio::test]
async fn a_browser_that_dies_during_a_searched_switch_says_the_side_may_be_changed() {
    let mut w = world(SS, false, ADMIN, None);
    w.dies_on_switch = true;
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && out.harness, "{}", out.detail);
    assert_eq!(app.now().loads_after_death, 0);
    assert!(out.detail.contains("The browser stopped answering."), "{}", out.detail);
    assert!(out.detail.contains("The account could not be put back to the Self Service side."), "{}", out.detail);
    assert_eq!(remembered_for(&route, "admin"), None);
}

#[tokio::test]
async fn an_old_page_that_lingers_is_not_a_refusal() {
    let mut w = world(SS, false, ADMIN, None);
    w.linger = std::time::Duration::from_millis(2_500);
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let out = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await.0;
    assert!(out.ok, "{}", out.detail);
}

#[tokio::test]
async fn a_starting_address_that_could_not_be_read_proves_nothing() {
    let mut w = real_world(ADMIN, true, ADMIN, None);
    w.address_unread = true;
    let (mut d, _app) = app(w);
    let (dir, route) = project(real_area(json!({})));
    let before = file(&dir);
    assert!(run(&mut d, &route).await.0.ok);
    assert_eq!(file(&dir), before);
}

#[tokio::test]
async fn only_what_was_really_in_force_is_named() {
    let mut w = world(SS, false, ADMIN, None);
    (w.two_sides, w.link_for_all) = (false, false);
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok && !out.detail.contains("It was opened"), "{}", out.detail);
}

// Round 3: one rule for what a case says, one for the account.

fn no_side_saved(side: &str) -> String {
    format!("\"{AREA}\" was opened on the {side} side; the area has no side saved.")
}

/// The same project somewhere else: everything the session remembers is gone,
/// as after a restart.
fn restarted(dir: &tempfile::TempDir) -> (tempfile::TempDir, Route) {
    project(saved(dir))
}

#[tokio::test]
async fn a_side_the_account_was_left_on_is_still_said_after_a_restart() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    let (_new, route) = restarted(&dir);
    app.count_again();
    let out = run_as(&mut d, &route, Some("admin")).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(SS)));
    assert_eq!(app.goes(), ["Self Service/flat"]);
}

/// A trip that fails on the item: the account is as it was afterwards.
async fn failed_trip(w: World, extra: Value) -> (ActionOutcome, App, tempfile::TempDir) {
    let (mut d, app) = app(w);
    let (dir, route) = project(area(extra));
    let (out, _) = run(&mut d, &route).await;
    assert!(!out.ok, "{}", out.detail);
    holds_given_back(&d);
    (out, app, dir)
}

fn covered(mut w: World) -> World {
    w.covered = true;
    w
}

#[tokio::test]
async fn a_recorded_side_switched_to_for_a_trip_that_fails_is_put_back() {
    let (_, app, _dir) = failed_trip(covered(world(SS, false, ADMIN, None)), json!({ "mode": ADMIN })).await;
    assert_eq!(app.now().side, SS);
}

#[tokio::test]
async fn a_side_chosen_by_a_control_is_put_back_when_the_trip_fails() {
    let recorded = json!({ "preferences": { GROUP: false } });
    let (_, app, _dir) = failed_trip(covered(world(SS, false, ADMIN, None)), recorded).await;
    assert_eq!(app.now().side, SS);
}

#[tokio::test]
async fn a_recorded_setting_changed_for_a_trip_that_fails_is_put_back() {
    let recorded = json!({ "preferences": { GROUP: false } });
    let (_, app, _dir) = failed_trip(world(ADMIN, true, "nowhere", None), recorded).await;
    assert!(app.now().group);
}

#[tokio::test]
async fn a_remembered_side_switched_to_for_a_trip_that_fails_is_put_back() {
    let (mut d, app) = app(without_the_right());
    let (_dir, route) = project(area(json!({})));
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    again(&app, ADMIN);
    app.w.lock().unwrap().covered = true;
    assert!(!run_as(&mut d, &route, Some("admin")).await.ok);
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn a_browser_that_dies_as_the_side_is_clicked_is_said_to_leave_it_changed() {
    let mut w = world(SS, false, ADMIN, None);
    w.dies_on_switch = true;
    let (out, _, _dir) = {
        let (mut d, app) = app(w);
        let (dir, route) = project(area(json!({ "preferences": { GROUP: false } })));
        let (out, _) = run(&mut d, &route).await;
        (out, app, dir)
    };
    assert!(out.harness, "{}", out.detail);
    assert!(out.detail.contains("The account could not be put back to the Self Service side."), "{}", out.detail);
}

#[tokio::test]
async fn a_fully_known_area_leaves_the_account_where_the_trip_took_it() {
    let known = json!({ "mode": ADMIN, "preferences": { GROUP: false } });
    let (_, app, _dir) = failed_trip(covered(world(SS, false, ADMIN, None)), known).await;
    assert_eq!(app.now().side, ADMIN);
}

#[tokio::test]
async fn a_control_that_is_on_neither_side_is_not_looked_for_again() {
    let mut w = world(SS, false, SS, None);
    w.no_control = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({ "preferences": { GROUP: false } })));
    let (out, _) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Self Service/flat"]);
    assert_eq!(app.now().side, SS);
    assert_eq!(holds_given_back(&d), 2, "there and back: {:?}", d.holds);
    assert_eq!(kept(&dir).0, None);
    app.count_again();
    assert!(run(&mut d, &route).await.0.ok);
    assert_eq!(holds_given_back(&d), 2, "not switched again: {:?}", d.holds);
}

#[tokio::test]
async fn a_refused_side_chosen_by_a_control_says_where_the_setting_is() {
    let mut w = world(SS, false, ADMIN, None);
    w.two_sides = false;
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({ "preferences": { GROUP: false } })));
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    let sentence = format!("This account could not be switched to the {ADMIN} side, where {GROUP} is set. It may have no access to that side.");
    assert!(out.detail.ends_with(&sentence), "{}", out.detail);
}

// One slow answer while the side is switched.

async fn slow_switch(w: World, extra: Value, nth: &[usize]) -> (ActionOutcome, App) {
    let mut w = w;
    (w.slow_switches, w.linger) = (nth.to_vec(), std::time::Duration::from_millis(300));
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(extra));
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    (out, app)
}

#[tokio::test]
async fn a_slow_look_does_not_end_an_ordinary_trips_switch() {
    let (out, app) = slow_switch(world(SS, false, ADMIN, None), json!({ "mode": ADMIN }), &[1]).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Admin/flat"]);
}

#[tokio::test]
async fn a_slow_look_does_not_end_a_searched_switch() {
    let (out, app) = slow_switch(world(SS, false, ADMIN, None), json!({}), &[1]).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(app.goes(), ["Self Service/flat", "Self Service/flat", "Admin/flat"]);
}

#[tokio::test]
async fn a_slow_look_does_not_end_the_switch_that_puts_back() {
    let (out, app) = slow_switch(world(SS, false, "nowhere", None), json!({}), &[2]).await;
    assert!(!out.ok && !out.detail.contains("could not be put back"), "{}", out.detail);
    assert_eq!(app.now().side, SS);
}

#[tokio::test]
async fn an_arrival_on_the_other_side_blocks_saving_a_remembered_one() {
    let (mut d, app) = app(without_the_right());
    let (dir, route) = project(area(json!({})));
    let before = file(&dir);
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    // This one arrives on Admin at once, proving nothing.
    app.w.lock().unwrap().no_right = false;
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, Some("second")).await.ok);
    app.w.lock().unwrap().no_right = true;
    again(&app, ADMIN);
    assert!(run_as(&mut d, &route, Some("third")).await.ok);
    assert_eq!(file(&dir), before);
}

// Closing fixes.

const SIDE_UNREAD: &str = "The side for \"Leave Requests\" could not be read; the area has no side saved.";
/// Said for an area whose saved side could not be looked for.
const SAVED_UNREAD: &str = "The side for \"Leave Requests\" could not be read; the area is saved for the Admin side.";

#[tokio::test]
async fn a_side_link_that_is_slow_to_show_is_waited_for_before_the_clicks() {
    let mut w = world(ADMIN, false, ADMIN, None);
    w.late_link = 4;
    let (mut d, _app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &slow(), "test", Some("admin")).await;
    assert_eq!(out.detail, format!("Go to {AREA} ({})", no_side_saved(ADMIN)));
}

#[tokio::test]
async fn an_account_with_no_side_link_is_told_so_and_waited_for_only_once() {
    let mut w = world(ADMIN, false, ADMIN, None);
    (w.two_sides, w.link_for_all) = (false, false);
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({})));
    let patient = Timing { expect_ms: 900, ..quick() };
    let mut took = Vec::new();
    for _ in 0..2 {
        app.count_again();
        let began = std::time::Instant::now();
        let (out, _) = reach_module_noted(&mut d, &route, TripFrom::SignIn, &patient, "test", Some("admin")).await;
        assert_eq!(out.detail, format!("Go to {AREA} ({SIDE_UNREAD})"));
        took.push(began.elapsed());
    }
    assert!(took[0].as_millis() >= 900 && took[1].as_millis() < 500, "{took:?}");
}

#[tokio::test]
async fn a_pop_up_closed_while_looking_for_a_control_keeps_its_note() {
    let mut w = world(SS, false, SS, None);
    (w.no_control, w.popup) = (true, true);
    let (mut d, _app) = app(w);
    let (dir, _route) = project(area(json!({ "preferences": { GROUP: false } })));
    let mut recipe = serde_json::to_value(recipe()).unwrap();
    recipe["close_when_shown"] = json!([ { "name": "cookie banner", "error": true, "shown": { "css": "#popup" }, "close": { "css": "#popup-x" } } ]);
    let recipe: SignInRecipe = serde_json::from_value(recipe).unwrap();
    let route = Route::new(&recipe, saved(&dir)).teaching(dir.path(), ORG, PROJECT);
    let (out, notes) = run(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    let said = notes.join("; ");
    assert!(said.contains("cookie banner") && !said.contains("switched from"), "{said}");
}

#[tokio::test]
async fn a_stop_during_the_put_back_of_an_ordinary_trip_does_not_cut_it_short() {
    let stop = Arc::new(AtomicBool::new(false));
    let mut w = world(SS, false, ADMIN, None);
    (w.covered, w.stop_at_second_switch) = (true, Some(stop.clone()));
    let (mut d, app) = app(w);
    let (_dir, route) = project(area(json!({ "mode": ADMIN })));
    let (out, _) =
        reach_module_noted_stoppable(&mut d, &route, TripFrom::SignIn, &quick(), Some(&stop), "test", Some("admin")).await;
    assert!(stop.load(Ordering::SeqCst), "the Stop was not pressed during the put-back");
    assert!(!out.ok && !out.detail.contains("could not be put back"), "{}", out.detail);
    assert_eq!(app.now().side, SS);
}

#[tokio::test]
async fn an_unattended_runs_record_carries_its_side_sentence_once() {
    let (mut d, _app) = app(world(ADMIN, false, ADMIN, None));
    let (dir, route) = project(area(json!({})));
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "t", "area": AREA,
        "steps": [ { "step_number": 1, "actions": [ { "kind": "return_to_area" }, { "kind": "return_to_area" } ] } ]
    }))
    .unwrap();
    let mut lease = Held::supervised();
    let cancel = AtomicBool::new(false);
    let record = v2_lib::autorun::replay::run_case_as(
        &mut d, dir.path(), ORG, PROJECT, &mut lease, &script, None, Some(&route), &quick(), &cancel, false, &mut |_| {},
    )
    .await;
    assert_eq!(record.notice.as_deref(), Some(no_side_saved(ADMIN).as_str()), "{record:?}");
}

#[tokio::test]
async fn a_repair_whose_old_path_is_searched_for_and_arrives_says_the_side() {
    let _leases = crate::serial::account_leases();
    let (d, _app) = app(without_the_right());
    let (dir, _route) = project(area(json!({})));
    let (mut browser, _) = crate::autorun_discovery::slot(d, crate::autorun_discovery::exploring("Leave"));
    browser.as_mut().unwrap().account = Some("admin".into());
    v2_lib::autorun::recipe::save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(dir.path(), &[crate::common::account()]).unwrap();
    let clicks = saved(&dir).clicks;
    let (status, out) = v2_lib::ai_bridge::repair_area_in(&mut browser, dir.path(), ORG, PROJECT, AREA, "Leave", clicks, "moved", &quick()).await;
    assert_eq!(status, 409, "{out}");
    assert!(out.contains("nothing to repair") && out.contains(&found_on(SS, ADMIN)), "{out}");
}

#[tokio::test]
async fn a_blocked_save_keeps_what_the_trip_said_of_the_side() {
    let (mut d, _app) = app(world(ADMIN, false, ADMIN, None));
    let (dir, route) = project(area(json!({})));
    d.save_blocked = Some("a save was stopped".into());
    let (out, _) = v2_lib::autorun::replay::trip_to_module_noted(
        &mut d, dir.path(), &route, TripFrom::SignIn, &quick(), None, "test", Some("admin"),
    )
    .await;
    assert!(!out.ok);
    assert_eq!(out.detail, format!("a save was stopped. {}", no_side_saved(ADMIN)));
}

/// A Stop answers with no words of a trip: what could not be put back is
/// added to it, and the side sentences go beside it, for the case.
#[test]
fn a_stopped_replays_answer_keeps_what_could_not_be_put_back() {
    use v2_lib::autorun::area_learning::Said;
    use v2_lib::autorun::replay_to::{ReplayAnswer, ReplayEnd};
    let said = Said { side: vec![SIDE_UNREAD.into()], lost: vec!["the side could not be put back".into()] };
    let answer = ReplayAnswer::with_tabs(ReplayEnd::Stopped { step: 2 }, vec![], None).with_said(said);
    assert!(answer.sentence.ends_with(". the side could not be put back"), "{}", answer.sentence);
    assert_eq!(answer.side_notes, [SIDE_UNREAD]);
}

// The final fix wave.

/// The kept browser's trip: from a page already in use.
async fn kept_go(d: &mut ScriptedDriver, route: &Route) -> ActionOutcome {
    reach_module_noted(d, route, TripFrom::Elsewhere, &quick(), "test", Some("admin")).await.0
}

#[tokio::test]
async fn a_kept_browser_sets_a_recorded_setting_before_its_first_go() {
    for same_name in [false, true] {
        let mut w = real_world(ADMIN, false, ADMIN, Some(true));
        w.elsewhere = same_name;
        let (mut d, app) = app(w);
        let (_dir, route) = project(real_area(json!({ "mode": ADMIN, "preferences": { GROUP: true } })));
        let out = kept_go(&mut d, &route).await;
        assert!(out.ok, "{same_name}: {}", out.detail);
        assert_eq!(app.goes(), ["Admin/grouped"], "{same_name}");
        assert_eq!(d.holds, [true, false], "{same_name}: held for the change alone");
    }
}

#[tokio::test]
async fn a_recorded_setting_that_already_matches_costs_one_read_and_no_load() {
    let (mut d, app) = app(real_world(ADMIN, true, ADMIN, Some(true)));
    let (_dir, route) = project(real_area(json!({ "mode": ADMIN, "preferences": { GROUP: true } })));
    let out = kept_go(&mut d, &route).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(*app.loads.lock().unwrap(), 0);
    assert!(d.holds.is_empty(), "{:?}", d.holds);
    let reads = d.calls.iter().filter(|(_, p)| p["functionDeclaration"] == CONTROL_STATE_JS).count();
    assert_eq!(reads, 1);
}

#[tokio::test]
async fn an_area_saved_for_a_side_that_cannot_be_read_says_so_on_the_case() {
    let mut w = world(ADMIN, false, ADMIN, None);
    (w.two_sides, w.link_for_all) = (false, false);
    let (mut d, _app) = app(w);
    let (dir, route) = project(area(json!({ "mode": ADMIN, "preferences": { GROUP: false } })));
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "t", "area": AREA,
        "steps": [ { "step_number": 1, "actions": [ { "kind": "return_to_area" } ] } ]
    }))
    .unwrap();
    let mut lease = Held::supervised();
    let cancel = AtomicBool::new(false);
    let record = v2_lib::autorun::replay::run_case_as(
        &mut d, dir.path(), ORG, PROJECT, &mut lease, &script, None, Some(&route), &quick(), &cancel, false, &mut |_| {},
    )
    .await;
    assert_eq!(record.notice.as_deref(), Some(SAVED_UNREAD), "{record:?}");
}

fn slow_home(mut recipe: serde_json::Value) -> SignInRecipe {
    recipe["home_ready"] = json!({ "shown": { "css": "#content" }, "within_ms": 3600 });
    serde_json::from_value(recipe).unwrap()
}

/// One trip in a browser of its own (a page already waited for is not waited
/// for again): the outcome, the goes made and how long it took.
async fn fresh_trip(route: &Route, w: World) -> (ActionOutcome, Vec<String>, u128) {
    let (mut d, app) = app(w);
    let began = std::time::Instant::now();
    let out = run_as(&mut d, route, Some("admin")).await;
    (out, app.goes(), began.elapsed().as_millis())
}

#[tokio::test]
async fn a_home_page_that_was_slow_on_a_trip_that_arrived_is_waited_for_less_and_still_learned_from() {
    let (dir, _route) = project(area(json!({})));
    let route = Route::new(&slow_home(serde_json::to_value(recipe()).unwrap()), saved(&dir)).teaching(dir.path(), ORG, PROJECT);
    let there = || world(ADMIN, false, ADMIN, None);
    let (out, _, first) = fresh_trip(&route, there()).await;
    assert!(out.ok, "{}", out.detail);
    let (_, _, second) = fresh_trip(&route, there()).await;
    assert!(first >= 3600 && (3000..3500).contains(&second), "{first} {second}");

    // Running out of the short wait does not stop a search.
    let (out, goes, _) = fresh_trip(&route, world(ADMIN, false, SS, None)).await;
    assert!(out.ok && goes.len() > 2, "{} {goes:?}", out.detail);

    // Content seen again: the next wait is the whole one.
    let mut shown = there();
    shown.content = true;
    fresh_trip(&route, shown).await;
    let (_, _, after) = fresh_trip(&route, there()).await;
    assert!(after >= 3600, "{after}");
}

#[tokio::test]
async fn a_failure_after_a_stop_was_asked_for_is_a_stop() {
    let stop = Arc::new(AtomicBool::new(false));
    let mut w = world(ADMIN, false, ADMIN, None);
    w.covered = true;
    let (mut d, app) = app(w);
    let asked = stop.clone();
    *app.on_go.lock().unwrap() = Some(Box::new(move |_| asked.store(true, Ordering::SeqCst)));
    let (_dir, route) = project(area(json!({ "mode": ADMIN, "preferences": { GROUP: false } })));
    let (out, _) =
        reach_module_noted_stoppable(&mut d, &route, TripFrom::SignIn, &quick(), Some(&stop), "test", Some("admin")).await;
    assert_eq!(out.detail, AFTER_STOP);
}

#[tokio::test]
async fn a_side_found_by_a_search_past_an_unreadable_setting_is_kept_for_that_account_only() {
    let mut w = world(SS, false, ADMIN, None);
    w.unreadable = true;
    let (mut d, app) = app(w);
    let (dir, route) = project(area(json!({})));
    let out = run_as(&mut d, &route, Some("admin")).await;
    assert!(out.ok, "{}", out.detail);
    assert_eq!(saved(&dir).mode, None);
    again(&app, SS);
    assert!(run_as(&mut d, &route, Some("admin")).await.ok);
    assert_eq!(app.goes(), ["Admin/flat"], "the account goes straight there");
    // A second account's proof of the same side saves nothing from that one.
    again(&app, SS);
    run_as(&mut d, &route, Some("other")).await;
    assert_eq!(saved(&dir).mode, None);
}

fn error_box() -> serde_json::Value {
    let mut recipe = serde_json::to_value(recipe()).unwrap();
    recipe["close_when_shown"] =
        json!([ { "name": "page load error", "error": true, "shown": { "css": "#popup" }, "close": { "css": "#popup-x" } } ]);
    recipe
}

#[tokio::test]
async fn a_message_up_is_closed_before_the_side_is_switched_and_before_a_setting_is_changed() {
    for (preferences, before) in [(json!({}), "#offer-ss"), (json!({ GROUP: true }), "#userimg")] {
        let mode = if preferences == json!({}) { SS } else { ADMIN };
        let mut w = world(ADMIN, false, mode, None);
        (w.popup, w.popup_closes) = (true, true);
        let (mut d, app) = app(w);
        let (dir, _route) = project(area(json!({ "mode": mode, "preferences": preferences })));
        let recipe: SignInRecipe = serde_json::from_value(error_box()).unwrap();
        let route = Route::new(&recipe, saved(&dir)).teaching(dir.path(), ORG, PROJECT);
        run_as(&mut d, &route, Some("admin")).await;
        let clicked = app.now().clicked;
        let at = |css: &str| clicked.iter().position(|c| c == css);
        assert!(at("#popup-x").is_some() && at("#popup-x") < at(before), "{before}: {clicked:?}");
    }
}

// ---- an unattended run that runs a case twice, or not at all --------------

struct Drivers(std::collections::VecDeque<ScriptedDriver>);

impl v2_lib::autorun::replay::Browsers for Drivers {
    type D = ScriptedDriver;
    async fn open(&mut self) -> Result<Self::D, String> {
        self.0.pop_front().ok_or_else(|| "no browser left".to_string())
    }
    async fn close(&mut self, _d: Self::D) {}
}

/// The network is there before the case, gone after its first go.
struct Drops {
    asked: usize,
    wait: v2_lib::autorun::network::WaitEnd,
}

impl v2_lib::autorun::replay::ResetGate for Drops {
    async fn wait(&mut self, _reset: &v2_lib::autorun::plan::Pause, _remaining: &[i32], _cancel: &AtomicBool) -> bool {
        true
    }
    async fn network(&mut self) -> v2_lib::autorun::network::Network {
        use v2_lib::autorun::network::Network;
        self.asked += 1;
        if self.asked == 2 { Network::Unreachable } else { Network::Reachable }
    }
    async fn wait_for_network(&mut self, _before: i32, _cancel: &AtomicBool) -> v2_lib::autorun::network::WaitEnd {
        self.wait
    }
}

/// One failing case at the sideless area, run on `sides` in turn; its record's
/// notice.
async fn dropped_run(sides: &[&'static str], wait: v2_lib::autorun::network::WaitEnd) -> Option<String> {
    use v2_lib::autorun::preconditions::{NoDb, PreconditionDb, NEED_DB};
    let _leases = crate::serial::account_leases();
    let (dir, _route) = project(area(json!({})));
    let root = dir.path();
    v2_lib::autorun::recipe::save_recipe(root, ORG, PROJECT, &recipe()).unwrap();
    v2_lib::autorun::accounts::save_accounts(root, &[crate::common::account()]).unwrap();
    let script: CaseScript = serde_json::from_value(json!({
        "case_id": 7, "title": "t", "area": AREA, "account": "admin",
        "steps": [ { "step_number": 1, "actions": [ { "kind": "expect_visible", "selector": { "css": "#nothing" } } ] } ]
    }))
    .unwrap();
    v2_lib::autorun::store::save_script(root, &script).unwrap();
    let mut browsers = Drivers(sides.iter().map(|&s| app(world(s, false, s, None)).0).collect());
    let mut run: v2_lib::autorun::LocalRun = serde_json::from_value(json!({
        "id": "wave", "pbi_id": 1, "started_at": "1", "cases": [], "mode": "unattended"
    }))
    .unwrap();
    let cases = [v2_lib::autorun::replay::CaseToRun { case_id: 7, title: "t".into(), module: None }];
    let mut gate = Drops { asked: 0, wait };
    v2_lib::autorun::replay::run_cases_planned(
        &mut browsers, root, ORG, PROJECT, &mut run, &cases, None, false, &quick(), &AtomicBool::new(false),
        &PreconditionDb::<NoDb>::Missing(NEED_DB.to_string()), &[], &mut gate, &mut |_| {},
    )
    .await
    .unwrap();
    run.cases.last().unwrap().notice.clone()
}

#[tokio::test]
async fn a_rerun_case_says_only_the_side_its_last_try_used() {
    let notice = dropped_run(&[ADMIN, SS], v2_lib::autorun::network::WaitEnd::Resumed).await;
    assert_eq!(notice.as_deref(), Some(no_side_saved(SS).as_str()));
}

#[tokio::test]
async fn a_case_left_for_the_network_still_says_the_side() {
    let notice = dropped_run(&[ADMIN], v2_lib::autorun::network::WaitEnd::GaveUp).await;
    assert_eq!(notice.as_deref(), Some(no_side_saved(ADMIN).as_str()));
}
