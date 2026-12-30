//! The app sets each account's menu preferences after a sign-in, from the
//! project's recipe and the area's record (`autorun::menu_setup`), and an
//! area is recorded with the values in force.

use crate::common::{account, quick, ready_probe, ScriptedDriver};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use v2_lib::ai_bridge::{discover_area_in, DiscoveryBrowser, DiscoveryParts};
use v2_lib::autorun::accounts::save_accounts;
use v2_lib::autorun::lease::Held;
use std::time::{Duration, Instant};
use v2_lib::autorun::menu_setup::{match_mode, side_settle_cap, CONTROL_STATE_JS, SIDE_SETTLE_CAP};
use v2_lib::autorun::nav::{find_area, go_to_module_noted, load_nav, ModulePath, Route, TripFrom};
use v2_lib::autorun::recipe::{save_recipe, SignInRecipe};
use v2_lib::browser::actions::{settle, settle_within, SettleFor, Settled, CHECK_TEXT_JS, HIGHLIGHT_JS, SETTLE_CAP};
use v2_lib::browser::cdp::{Driver, Event};
use v2_lib::browser::input::{FOCUS_JS, HAS_FOCUS_JS, PROBE_JS, SHOWN_JS};
use v2_lib::browser::locator::{Target, VISIBLE_JS};
use v2_lib::browser::net_record::{NetQuiet, NetRecord, LONG_LIVED};
use v2_lib::browser::timing::Timing;
use v2_lib::commands::autorun::{DiscoveryState, GuardOwner};

const ORG: &str = "acme";
const PROJECT: &str = "Web";
const GROUP: &str = "Group Menu Items";

/// The page as the tests see it: a user menu whose Preferences dialog holds
/// one switch (`#SectionWiseMode`). Changing it and closing the dialog
/// saves it and reloads the page (the menu opener runs again). `#leave`
/// is the area's one click.
struct App {
    log: Arc<Mutex<Vec<String>>>,
    /// The switch, as the account has it saved.
    saved: Arc<AtomicBool>,
    /// The switch while the dialog is open.
    shown: Arc<AtomicBool>,
    /// The element last probed, which the next mouse release lands on.
    probed: Arc<Mutex<String>>,
    /// The Preferences link is not on the page.
    link_missing: Arc<AtomicBool>,
    /// The mode the account is in ("" for an account with only one).
    mode: Arc<Mutex<String>>,
    /// The switch is not in the page at all.
    control_missing: Arc<AtomicBool>,
    /// Two elements answer to the Preferences link.
    link_twice: Arc<AtomicBool>,
    /// The switch is in the page on the Admin side only.
    admin_only: Arc<AtomicBool>,
    /// Changing a switch saves it, and the page then reloads by itself.
    reloads_on_toggle: Arc<AtomicBool>,
    /// The dialog's close control is never there.
    close_missing: Arc<AtomicBool>,
    /// The switch reads as off until the dialog has been opened.
    off_until_opened: Arc<AtomicBool>,
    /// How many more looks find the document not ready: the switch reads as
    /// off for as long as it is not.
    loading: Arc<AtomicUsize>,
    /// The second switch, as saved and as shown.
    compact_saved: Arc<AtomicBool>,
    compact_shown: Arc<AtomicBool>,
    /// The page will not take the reload sentinel.
    no_sentinel: Arc<AtomicBool>,
    /// The close control is covered, and a reload comes as it is tried.
    late_reload: Arc<AtomicBool>,
}

impl App {
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
    fn count(&self, entry: &str) -> usize {
        self.log().iter().filter(|l| *l == entry).count()
    }
}

fn app(saved_on: bool) -> (ScriptedDriver, App) {
    app_at(saved_on, "/")
}

fn app_at(saved_on: bool, at: &str) -> (ScriptedDriver, App) {
    let app = App {
        log: Arc::new(Mutex::new(vec![])),
        saved: Arc::new(AtomicBool::new(saved_on)),
        shown: Arc::new(AtomicBool::new(saved_on)),
        probed: Arc::new(Mutex::new(String::new())),
        link_missing: Arc::new(AtomicBool::new(false)),
        mode: Arc::new(Mutex::new(String::new())),
        control_missing: Arc::new(AtomicBool::new(false)),
        link_twice: Arc::new(AtomicBool::new(false)),
        admin_only: Arc::new(AtomicBool::new(false)),
        reloads_on_toggle: Arc::new(AtomicBool::new(false)),
        close_missing: Arc::new(AtomicBool::new(false)),
        off_until_opened: Arc::new(AtomicBool::new(false)),
        loading: Arc::new(AtomicUsize::new(0)),
        compact_saved: Arc::new(AtomicBool::new(false)),
        compact_shown: Arc::new(AtomicBool::new(false)),
        no_sentinel: Arc::new(AtomicBool::new(false)),
        late_reload: Arc::new(AtomicBool::new(false)),
    };
    let (no_sentinel, late_reload) = (app.no_sentinel.clone(), app.late_reload.clone());
    let (control_missing, link_twice) = (app.control_missing.clone(), app.link_twice.clone());
    let (admin_only, reloads_on_toggle, close_missing, off_until_opened, loading) = (
        app.admin_only.clone(),
        app.reloads_on_toggle.clone(),
        app.close_missing.clone(),
        app.off_until_opened.clone(),
        app.loading.clone(),
    );
    let (compact_saved, compact_shown) = (app.compact_saved.clone(), app.compact_shown.clone());
    // What `window` holds: gone with every new document.
    let mut sentinel = false;
    // Looks left before a reload that is under way happens.
    let mut reload_in: Option<u32> = None;
    // The dialog's close button is on the page only while the dialog is.
    let dialog_open = Arc::new(AtomicBool::new(false));
    let (log, saved, shown, probed, link_missing, mode) = (
        app.log.clone(),
        app.saved.clone(),
        app.shown.clone(),
        app.probed.clone(),
        app.link_missing.clone(),
        app.mode.clone(),
    );
    let path = Arc::new(Mutex::new(at.to_string()));
    let mut last_css = String::new();
    let mut d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let object = params["objectId"].as_str().unwrap_or("").to_string();
        Ok(match method {
            "Page.navigate" => {
                sentinel = false;
                if close_missing.load(Ordering::SeqCst) {
                    log.lock().unwrap().push("load".to_string());
                }
                dialog_open.store(false, Ordering::SeqCst);
                *path.lock().unwrap() = v2_lib::autorun::nav::path_of(params["url"].as_str().unwrap_or(""));
                json!({ "frameId": "F", "loaderId": "L" })
            }
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" if params["expression"] == "location.href" => {
                json!({ "result": { "value": format!("https://hr.example.internal{}", path.lock().unwrap()) } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmMenuSetup = true" => {
                if no_sentinel.load(Ordering::SeqCst) {
                    return Err(v2_lib::browser::cdp::CdpError::Protocol {
                        method: method.to_string(),
                        message: "no".to_string(),
                    });
                }
                sentinel = true;
                json!({ "result": { "value": true } })
            }
            "Runtime.evaluate" if params["expression"] == "window.__tcmMenuSetup === true" => {
                if let Some(left) = reload_in {
                    if left == 0 {
                        reload_in = None;
                        sentinel = false;
                        dialog_open.store(false, Ordering::SeqCst);
                    } else {
                        reload_in = Some(left - 1);
                    }
                }
                json!({ "result": { "value": sentinel } })
            }
            "Runtime.evaluate" if params["expression"] == "document.readyState" => {
                let left = loading.load(Ordering::SeqCst);
                if left > 0 {
                    loading.store(left - 1, Ordering::SeqCst);
                }
                json!({ "result": { "value": if left > 0 { "loading" } else { "complete" } } })
            }
            "Runtime.evaluate" => json!({ "result": { "value": null } }),
            "Accessibility.getFullAXTree" => json!({ "nodes": [] }),
            "Network.getAllCookies" => json!({ "cookies": [] }),
            "Runtime.callFunctionOn" if f == PROBE_JS => {
                let mut probe = ready_probe();
                if object == "css:#closeprefs" && late_reload.load(Ordering::SeqCst) {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div.veil");
                    reload_in.get_or_insert(2);
                }
                *probed.lock().unwrap() = object;
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn" if f == CONTROL_STATE_JS => {
                let on = if object == "css:#compact" {
                    compact_shown.load(Ordering::SeqCst)
                } else {
                    let not_yet = loading.load(Ordering::SeqCst) > 0
                        || (off_until_opened.load(Ordering::SeqCst) && !dialog_open.load(Ordering::SeqCst));
                    !not_yet && shown.load(Ordering::SeqCst)
                };
                json!({ "result": { "value": on } })
            }
            "Runtime.callFunctionOn" if f == VISIBLE_JS || f == SHOWN_JS || f == HIGHLIGHT_JS || f == HAS_FOCUS_JS => {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if f == FOCUS_JS => json!({ "result": { "value": "text" } }),
            "Runtime.callFunctionOn" if f == CHECK_TEXT_JS => json!({ "result": { "value": true } }),
            "Runtime.callFunctionOn" => {
                if let Some(sel) = params["arguments"][0]["value"].as_str() {
                    last_css = sel.to_string();
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let now = mode.lock().unwrap().clone();
                let there = !(last_css == "#prefslink" && link_missing.load(Ordering::SeqCst))
                    && !(last_css == "#admin-shown" && now != "Admin")
                    && !(last_css == "#ss-shown" && now != "Self Service")
                    && !(last_css == "#SectionWiseMode" && control_missing.load(Ordering::SeqCst))
                    && !(last_css == "#closeprefs"
                        && (!dialog_open.load(Ordering::SeqCst) || close_missing.load(Ordering::SeqCst)))
                    && !(last_css == "#SectionWiseMode" && admin_only.load(Ordering::SeqCst) && now != "Admin");
                let one = |n: &str| json!({ "name": n, "value": { "objectId": format!("css:{last_css}") } });
                json!({ "result": if !there {
                    vec![]
                } else if last_css == "#prefslink" && link_twice.load(Ordering::SeqCst) {
                    vec![one("0"), one("1")]
                } else {
                    vec![one("0")]
                } })
            }
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                let on = probed.lock().unwrap().clone();
                match on.as_str() {
                    "css:#userimg" | "css:#prefslink" => {
                        log.lock().unwrap().push(format!("open {}", &on[5..]));
                        if on == "css:#prefslink" {
                            dialog_open.store(true, Ordering::SeqCst);
                        }
                        shown.store(saved.load(Ordering::SeqCst), Ordering::SeqCst);
                    }
                    "css:#SectionWiseMode" => {
                        log.lock().unwrap().push("click control".to_string());
                        shown.store(!shown.load(Ordering::SeqCst), Ordering::SeqCst);
                        if reloads_on_toggle.load(Ordering::SeqCst) {
                            saved.store(shown.load(Ordering::SeqCst), Ordering::SeqCst);
                            reload_in = Some(3);
                        }
                    }
                    "css:#compact" => {
                        log.lock().unwrap().push("click compact".to_string());
                        compact_shown.store(!compact_shown.load(Ordering::SeqCst), Ordering::SeqCst);
                        if reloads_on_toggle.load(Ordering::SeqCst) {
                            compact_saved.store(compact_shown.load(Ordering::SeqCst), Ordering::SeqCst);
                            reload_in = Some(3);
                        }
                    }
                    "css:#closeprefs" => {
                        log.lock().unwrap().push("click close".to_string());
                        dialog_open.store(false, Ordering::SeqCst);
                        saved.store(shown.load(Ordering::SeqCst), Ordering::SeqCst);
                        compact_saved.store(compact_shown.load(Ordering::SeqCst), Ordering::SeqCst);
                        // A page that saves when the dialog is closed reloads then.
                        if !reloads_on_toggle.load(Ordering::SeqCst) {
                            sentinel = false;
                        }
                    }
                    "css:#toggle" => log.lock().unwrap().push("click toggle".to_string()),
                    "css:#go" => *path.lock().unwrap() = "/hr/home/index".to_string(),
                    "css:#to-admin" | "css:#to-ss" => {
                        let to = if on == "css:#to-admin" { "Admin" } else { "Self Service" };
                        log.lock().unwrap().push(format!("switch {to}"));
                        *mode.lock().unwrap() = to.to_string();
                    }
                    "css:#leave" => {
                        log.lock().unwrap().push("click leave".to_string());
                        *path.lock().unwrap() = "/hr/leave".to_string();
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

fn recipe() -> SignInRecipe {
    serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "after_sign_in": [ { "kind": "click", "selector": { "css": "#toggle" } } ],
        "menu_preferences": {
            "open": [ { "css": "#userimg" }, { "css": "#prefslink" } ],
            "close": { "css": "#closeprefs" },
            "settings": [ { "name": GROUP, "control": { "css": "#SectionWiseMode" }, "on": false } ]
        },
        "modes": [
            { "name": "Admin", "shown": { "css": "#admin-shown" }, "switch": { "css": "#to-admin" } },
            { "name": "Self Service", "shown": { "css": "#ss-shown" }, "switch": { "css": "#to-ss" } }
        ],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap()
}

fn leave(preferences: Value) -> ModulePath {
    serde_json::from_value(json!({
        "module": "Leave",
        "clicks": [ { "css": "#leave" } ],
        "arrived": "/hr/leave",
        "recorded": "2026-10-21T10:00:00Z",
        "preferences": preferences
    }))
    .unwrap()
}

/// The trip a run makes right after a sign-in, and what it noted.
async fn trip(d: &mut ScriptedDriver, preferences: Value) -> (Result<String, String>, Vec<String>) {
    let route = Route::new(&recipe(), leave(preferences));
    let mut notes = Vec::new();
    let out = go_to_module_noted(d, &route, TripFrom::SignIn, &quick(), &mut notes).await;
    (out.map_err(|f| f.for_dialog()), notes)
}

/// A trip to the Leave area, recorded in `mode`, from a page in use.
async fn trip_in_mode(d: &mut ScriptedDriver, mode: Option<&str>) -> (Result<String, String>, Vec<String>) {
    let mut path = leave(json!({}));
    path.mode = mode.map(str::to_string);
    let route = Route::new(&recipe(), path);
    let mut notes = Vec::new();
    let out = go_to_module_noted(d, &route, TripFrom::Elsewhere, &quick(), &mut notes).await;
    (out.map_err(|f| f.for_dialog()), notes)
}

#[tokio::test]
async fn a_self_service_area_under_an_admin_account_switches_mode_first() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (out, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec!["switched from Admin to Self Service mode".to_string()]);
    let log = app.log();
    let switched = log.iter().position(|l| l == "switch Self Service").expect("the switch was clicked");
    let first = log.iter().position(|l| l == "click leave").expect("the path was walked");
    assert!(switched < first, "{log:?}");
    assert_eq!(*app.mode.lock().unwrap(), "Self Service");
}

#[tokio::test]
async fn an_admin_area_after_a_self_service_one_switches_back() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (_, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    // Already in the area's mode: nothing is clicked.
    let (_, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert!(notes.is_empty(), "{notes:?}");
    let (out, notes) = trip_in_mode(&mut d, Some("Admin")).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec!["switched from Self Service to Admin mode".to_string()]);
    assert_eq!(app.count("switch Admin"), 1, "{:?}", app.log());
    assert_eq!(*app.mode.lock().unwrap(), "Admin");
}

#[tokio::test]
async fn an_account_with_one_mode_skips_the_switch() {
    // No mode marker shows at all.
    let (mut d, app) = app(false);
    let (out, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.count("switch Self Service"), 0, "{:?}", app.log());
    // An area that recorded no mode never looks either.
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (_, notes) = trip_in_mode(&mut d, None).await;
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.count("switch Self Service"), 0, "{:?}", app.log());
}

#[tokio::test]
async fn a_mode_the_recipe_does_not_name_fails_the_trip() {
    let (mut d, _app) = app(false);
    let (out, _) = trip_in_mode(&mut d, Some("Manager")).await;
    assert_eq!(out, Err("the area's mode Manager is not one the recipe names".to_string()));
}

#[tokio::test]
async fn an_account_already_matching_changes_nothing() {
    // Off is what the recipe's areas need, and what the account has.
    let (mut d, app) = app(false);
    let (out, notes) = trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.count("click control"), 0, "{:?}", app.log());
    // The dialog was opened to look, and closed again.
    assert_eq!(app.log(), vec!["open userimg", "open prefslink", "click close", "click leave"]);
    // Nothing was let through the guard for it.
    assert!(d.holds.is_empty(), "{:?}", d.holds);
}

#[tokio::test]
async fn a_differing_preference_is_switched_once_and_the_next_sign_in_finds_it_set() {
    let (mut d, app) = app(true);
    let (out, notes) = trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned off")]);
    assert_eq!(app.count("click control"), 1, "{:?}", app.log());
    // The page keeps it off now: the next sign-in's trip clicks nothing.
    let (out, notes) = trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.count("click control"), 1, "{:?}", app.log());
}

#[tokio::test]
async fn an_area_that_recorded_a_value_gets_that_value() {
    let (mut d, app) = app(false);
    let (_, notes) = trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(notes, vec![format!("{GROUP} turned on")]);
    assert_eq!(app.count("click control"), 1, "{:?}", app.log());
}

#[tokio::test]
async fn after_a_change_the_menu_opener_runs_again() {
    let (mut d, app) = app(true);
    let (out, _) = trip(&mut d, json!({})).await;
    assert!(out.is_ok(), "{out:?}");
    let log = app.log();
    let changed = log.iter().position(|l| l == "click control").expect("the control was clicked");
    let closed = log.iter().position(|l| l == "click close").expect("the dialog was closed");
    let opener = log.iter().position(|l| l == "click toggle").expect("after_sign_in ran");
    assert!(changed < closed && closed < opener, "{log:?}");
}

#[tokio::test]
async fn a_dialog_that_will_not_open_notes_it_and_walks_on() {
    let (mut d, app) = app(true);
    app.link_missing.store(true, Ordering::SeqCst);
    let (out, notes) = trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()), "the trip walks on");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("menu preferences could not be checked: the preferences dialog would not open"), "{notes:?}");
    assert_eq!(app.count("click control"), 0, "{:?}", app.log());
}

#[tokio::test]
async fn a_no_save_case_still_sets_its_preferences() {
    let (mut d, app) = app(true);
    d.honour_hold = true;
    d.call("Fetch.enable", json!({})).await.unwrap();
    // The page posts the new preference when the switch is clicked.
    let probed = app.probed.clone();
    d.saves_when.push((
        Box::new(move |method, params| {
            method == "Input.dispatchMouseEvent"
                && params["type"] == "mouseReleased"
                && *probed.lock().unwrap() == "css:#SectionWiseMode"
        }),
        "POST".to_string(),
        "https://hr.example.internal/User/SetUserPreferences".to_string(),
    ));
    let (out, notes) = trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned off")]);
    assert_eq!(d.take_save_blocked(), None, "the preference save was stopped");
    assert!(d.take_saves_stopped().is_empty());
    // The allowance was taken for the change and given back.
    assert_eq!(d.holds, vec![true, false]);
    // A save anywhere else is still stopped afterwards.
    assert!(d.is_guarding_saves());
}

#[tokio::test]
async fn the_run_report_and_the_replay_answer_say_what_was_changed() {
    let (mut d, _app) = app(true);
    let route = Route::new(&recipe(), leave(json!({})));
    let out = v2_lib::autorun::nav::reach_module(&mut d, &route, TripFrom::SignIn, &quick(), "test", None).await;
    assert!(out.ok, "{out:?}");
    assert_eq!(out.detail, format!("Go to Leave ({GROUP} turned off)"));

    let reuse = v2_lib::autorun::replay_to::Reuse {
        menu: vec![format!("{GROUP} turned off")],
        ..Default::default()
    };
    assert_eq!(reuse.said(Some("admin")), Some(format!("Menu set up for admin: {GROUP} turned off.")));
    let reuse = v2_lib::autorun::replay_to::Reuse { went: Some("Leave".into()), ..reuse };
    assert_eq!(
        reuse.said(Some("admin")),
        Some(format!("Signed in already: went to Leave. Menu set up for admin: {GROUP} turned off."))
    );
}

// ------------------------------------------------------------ the area's record

pub(crate) struct FakeBrowser {
    pub(crate) d: ScriptedDriver,
    pub(crate) lease: Held,
    pub(crate) account: Option<String>,
    pub(crate) discovery: Option<DiscoveryState>,
    pub(crate) guarded_case: Option<i32>,
    pub(crate) guard_owner: Option<GuardOwner>,
}

impl DiscoveryBrowser for FakeBrowser {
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
    async fn alive(&mut self) -> bool {
        true
    }
    fn opened_by_assistant(&mut self) -> bool {
        false
    }
}

fn css(sel: &str) -> Target {
    serde_json::from_value(json!({ "css": sel })).unwrap()
}

#[tokio::test]
async fn an_area_save_records_the_preferences_in_force() {
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let (d, app) = app_at(true, "/hr/leave");
    let discovery = Some(DiscoveryState {
        area: Some("Leave".to_string()),
        account: Some("admin".to_string()),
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
    });
    let mut browser = Some(FakeBrowser {
        d,
        lease: Held::supervised(),
        account: Some("admin".to_string()),
        discovery,
        guarded_case: None,
        guard_owner: None,
    });
    let (status, body) =
        discover_area_in(&mut browser, dir.path(), ORG, PROJECT, "Leave Apply", "Leave", vec![css("#leave")], &quick()).await;
    assert_eq!(status, 200, "{body}");
    let said: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(said["saved"], true, "{body}");
    assert_eq!(said["preferences"], json!({ GROUP: true }), "{body}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    let saved = find_area(&nav, "leave apply").expect("the area was saved");
    assert_eq!(saved.preferences.get(GROUP), Some(&true));
    // Reading changes nothing in the account.
    assert_eq!(app.count("click control"), 0, "{:?}", app.log());
    // It is in the file for the next run to read.
    let file = std::fs::read_to_string(v2_lib::autorun::nav::nav_path(dir.path(), ORG, PROJECT)).unwrap();
    assert!(file.contains("\"preferences\""), "{file}");
}

#[tokio::test]
async fn an_area_save_records_the_mode_it_was_saved_in() {
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), ORG, PROJECT, &recipe()).unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let (d, app) = app_at(false, "/hr/leave");
    *app.mode.lock().unwrap() = "Admin".to_string();
    let discovery = Some(DiscoveryState {
        area: Some("Leave".to_string()),
        account: Some("admin".to_string()),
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
    });
    let mut browser = Some(FakeBrowser {
        d,
        lease: Held::supervised(),
        account: Some("admin".to_string()),
        discovery,
        guarded_case: None,
        guard_owner: None,
    });
    let (status, body) =
        discover_area_in(&mut browser, dir.path(), ORG, PROJECT, "Leave Apply", "Leave", vec![css("#leave")], &quick()).await;
    assert_eq!(status, 200, "{body}");
    let said: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(said["mode"], "Admin", "{body}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    let saved = find_area(&nav, "leave apply").expect("the area was saved");
    assert_eq!(saved.mode.as_deref(), Some("Admin"));
    // Reading the mode switches nothing.
    assert_eq!(app.count("switch Self Service"), 0, "{:?}", app.log());
}

// ----------------------------------------------------------------- the recipe

fn recipe_with(menu_preferences: Value) -> SignInRecipe {
    serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "menu_preferences": menu_preferences,
        "signed_in": { "css": "#marker" }
    }))
    .unwrap()
}

fn setting(name: &str, css: &str) -> Value {
    json!({ "name": name, "control": { "css": css }, "on": false })
}

#[test]
fn recipe_validate_refuses_an_empty_or_duplicate_preference() {
    let open = json!([ { "css": "#userimg" } ]);
    let close = json!({ "css": "#closeprefs" });
    let with = |open: &Value, settings: Value| recipe_with(json!({ "open": open, "close": close, "settings": settings }));

    assert!(with(&open, json!([setting(GROUP, "#a")])).validate().is_ok());
    let err = with(&json!([]), json!([setting(GROUP, "#a")])).validate().unwrap_err();
    assert!(err.contains("\"open\" needs at least one click"), "{err}");
    let err = with(&open, json!([])).validate().unwrap_err();
    assert!(err.contains("\"settings\" needs at least one setting"), "{err}");
    let err = with(&open, json!([setting("  ", "#a")])).validate().unwrap_err();
    assert!(err.contains("needs a name"), "{err}");
    let err = with(&open, json!([setting(GROUP, "#a"), setting("group menu items", "#b")])).validate().unwrap_err();
    assert!(err.contains("used twice"), "{err}");
    let err = with(&open, json!([setting(GROUP, "#{{password}}")])).validate().unwrap_err();
    assert!(err.contains("{{username}} and {{password}}"), "{err}");
    let err = recipe_with(json!({ "open": [ { "css": "#{{username}}" } ], "close": close, "settings": [setting(GROUP, "#a")] }))
        .validate()
        .unwrap_err();
    assert!(err.contains("{{username}} and {{password}}"), "{err}");
}

#[test]
fn recipe_validate_refuses_a_single_mode() {
    let mode = |name: &str, shown: &str| json!({ "name": name, "shown": { "css": shown }, "switch": { "css": "#sw" } });
    let with = |modes: Value| -> SignInRecipe {
        serde_json::from_value(json!({
            "start_url": "https://hr.example.internal/",
            "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
            "modes": modes,
            "signed_in": { "css": "#marker" }
        }))
        .unwrap()
    };
    assert!(with(json!([mode("Admin", "#a"), mode("Self Service", "#b")])).validate().is_ok());
    let err = with(json!([mode("Admin", "#a")])).validate().unwrap_err();
    assert!(err.contains("one mode is nothing to switch between"), "{err}");
    let err = with(json!([mode("Admin", "#a"), mode(" ", "#b")])).validate().unwrap_err();
    assert!(err.contains("needs a name"), "{err}");
    let err = with(json!([mode("Admin", "#a"), mode("admin", "#b")])).validate().unwrap_err();
    assert!(err.contains("used twice"), "{err}");
    let err = with(json!([mode("Admin", "#{{password}}"), mode("Self Service", "#b")])).validate().unwrap_err();
    assert!(err.contains("{{username}} and {{password}}"), "{err}");
    // None named is fine, and writes nothing.
    let none = with(json!([]));
    assert!(none.validate().is_ok());
    assert!(!serde_json::to_string(&none).unwrap().contains("modes"));
}

#[test]
fn a_recipe_without_preferences_reads_and_writes_as_before() {
    let plain: SignInRecipe = serde_json::from_value(json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#go" } } ],
        "signed_in": { "css": "#marker" }
    }))
    .unwrap();
    assert!(plain.menu_preferences.is_none());
    assert!(!serde_json::to_string(&plain).unwrap().contains("menu_preferences"));
    assert!(leave(json!({})).preferences.is_empty());
    assert!(!serde_json::to_string(&leave(json!({}))).unwrap().contains("preferences"));
}

/// The mode switch may save the mode on the server: a case that must save
/// nothing still reaches its area, the hold taken for exactly the switch.
#[tokio::test]
async fn a_no_save_case_whose_area_needs_the_other_mode_still_reaches_it() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    d.honour_hold = true;
    d.call("Fetch.enable", json!({})).await.unwrap();
    let probed = app.probed.clone();
    d.saves_when.push((
        Box::new(move |method, params| {
            method == "Input.dispatchMouseEvent"
                && params["type"] == "mouseReleased"
                && *probed.lock().unwrap() == "css:#to-ss"
        }),
        "POST".to_string(),
        "https://hr.example.internal/Home/SetMode".to_string(),
    ));
    let (out, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert_eq!(out, Ok("/hr/leave".to_string()), "the switch was stopped by the guard");
    assert_eq!(notes, vec!["switched from Admin to Self Service mode".to_string()]);
    assert_eq!(d.take_save_blocked(), None);
    assert!(d.take_saves_stopped().is_empty());
    assert_eq!(d.holds, vec![true, false], "held for the switch only, then given back");
    assert!(d.is_guarding_saves(), "the guard stands afterwards");
}

#[tokio::test]
async fn no_save_hold_is_taken_when_the_account_is_already_in_the_areas_mode() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Self Service".to_string();
    let (out, notes) = trip_in_mode(&mut d, Some("Self Service")).await;
    assert!(out.is_ok() && notes.is_empty(), "{out:?} {notes:?}");
    assert!(d.holds.is_empty(), "{:?}", d.holds);
}

// ------------------------------------------- areas that already exist (mapping)

use v2_lib::autorun::nav::put_path;
use v2_lib::commands::autorun::MappingRun;

/// A mapping run's own area "Leave Apply", saved earlier with `extra` fields
/// (preferences, mode) and the one click `#leave`.
fn mapped_before(root: &std::path::Path, extra: Value) {
    let mut path: Value = json!({
        "module": "Leave", "area": "Leave Apply", "clicks": [ { "css": "#leave" } ],
        "arrived": "/hr/leave", "recorded": "2026-10-20T10:00:00Z", "made_by": "mapping"
    });
    for (k, v) in extra.as_object().unwrap() {
        path[k] = v.clone();
    }
    put_path(root, ORG, PROJECT, serde_json::from_value(path).unwrap()).unwrap();
}

/// A mapping run over Leave saves "Leave Apply" again from `app`.
async fn map_again(root: &std::path::Path, d: ScriptedDriver) -> (u16, Value) {
    let discovery = Some(DiscoveryState {
        area: Some("Leave".to_string()),
        account: Some("admin".to_string()),
        started_at: 1,
        tried: Vec::new(),
        mapping: Some(MappingRun::new(&["Leave".to_string()])),
        case_id: None,
        no_save: false,
        call_no_save: false,
        call_case_id: None,
        explore: None,
        carried: Vec::new(),
        kept: Default::default(),
        signed_out: false,
        recording: None,
    });
    let mut browser = Some(FakeBrowser {
        d,
        lease: Held::supervised(),
        account: Some("admin".to_string()),
        discovery,
        guarded_case: None,
        guard_owner: None,
    });
    let (status, body) =
        discover_area_in(&mut browser, root, ORG, PROJECT, "Leave Apply", "Leave", vec![css("#leave")], &quick()).await;
    (status, serde_json::from_str(&body).unwrap_or(Value::String(body)))
}

fn project_files(dir: &std::path::Path) {
    save_recipe(dir, ORG, PROJECT, &recipe()).unwrap();
    save_accounts(dir, &[account()]).unwrap();
}

#[tokio::test]
async fn an_existing_area_with_the_same_clicks_gains_the_mode_and_preferences_it_lacks() {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    mapped_before(dir.path(), json!({}));
    let (d, app) = app_at(true, "/hr/leave");
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (status, said) = map_again(dir.path(), d).await;
    assert_eq!(status, 200, "{said}");
    assert!(said.get("unchanged").is_none(), "not answered as unchanged: {said}");
    assert_eq!(said["saved"], true, "{said}");
    assert_eq!(said["message"], "unchanged path; recorded its mode/menu preferences", "{said}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    let saved = find_area(&nav, "leave apply").unwrap();
    assert_eq!(saved.mode.as_deref(), Some("Admin"));
    assert_eq!(saved.preferences.get(GROUP), Some(&true));
    assert_eq!(saved.clicks.len(), 1, "the clicks stand as they were");
    // Run again: now it is unchanged for real.
    let (d, app) = app_at(true, "/hr/leave");
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (_, said) = map_again(dir.path(), d).await;
    assert_eq!((said["saved"].clone(), said["unchanged"].clone()), (json!(false), json!(true)), "{said}");
}

#[tokio::test]
async fn a_failed_read_keeps_what_the_area_already_held() {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    mapped_before(dir.path(), json!({ "mode": "Self Service", "preferences": { GROUP: false } }));
    // The preferences dialog will not open, and no mode shows.
    let (d, app) = app_at(true, "/hr/leave");
    app.link_missing.store(true, Ordering::SeqCst);
    let (status, said) = map_again(dir.path(), d).await;
    assert_eq!(status, 200, "{said}");
    assert_eq!((said["saved"].clone(), said["unchanged"].clone()), (json!(false), json!(true)), "{said}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    let saved = find_area(&nav, "leave apply").unwrap();
    assert_eq!(saved.mode.as_deref(), Some("Self Service"));
    assert_eq!(saved.preferences.get(GROUP), Some(&false));
}

#[tokio::test]
async fn a_repair_keeps_the_mode_and_preferences_it_read() {
    use v2_lib::ai_bridge::repair_area_in;
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    // A person's area whose old click no longer exists, recorded with no mode.
    let old: ModulePath = serde_json::from_value(json!({
        "module": "Leave", "area": "Leave Apply", "clicks": [ { "css": "#old" } ],
        "arrived": "/hr/leave", "recorded": "2026-10-20T10:00:00Z"
    }))
    .unwrap();
    put_path(dir.path(), ORG, PROJECT, old).unwrap();
    let (d, app) = app_at(true, "/hr/leave");
    *app.mode.lock().unwrap() = "Admin".to_string();
    let discovery = Some(DiscoveryState {
        area: Some("Leave".to_string()),
        account: Some("admin".to_string()),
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
    });
    let mut browser = Some(FakeBrowser {
        d,
        lease: Held::supervised(),
        account: Some("admin".to_string()),
        discovery,
        guarded_case: None,
        guard_owner: None,
    });
    let (status, body) = repair_area_in(
        &mut browser, dir.path(), ORG, PROJECT, "Leave Apply", "", vec![css("#leave")], "the menu item moved", &quick(),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    let saved = find_area(&nav, "leave apply").unwrap();
    assert!(saved.repaired_by_assistant.is_some(), "{saved:?}");
    assert_eq!(saved.mode.as_deref(), Some("Admin"));
    assert!(saved.preferences.contains_key(GROUP), "{:?}", saved.preferences);
}

// ---------------------------------------------- the person's recording

/// The recording saves the state it STARTED in: read before the first click
/// is captured, so a recording that clicks "Switch to Self Service" is still
/// for the mode it began in, and a fresh browser's check begins there too.
#[tokio::test]
async fn a_recording_reads_the_mode_and_preferences_it_starts_in() {
    use v2_lib::commands::autorun_record::read_start_state;
    let (mut d, app) = app_at(true, "/");
    *app.mode.lock().unwrap() = "Admin".to_string();
    let (prefs, mode) = read_start_state(&mut d, &recipe(), &quick()).await;
    assert_eq!(prefs, Some([(GROUP.to_string(), true)].into_iter().collect()));
    assert_eq!(mode.as_deref(), Some("Admin"));
    // Then the recorded clicks switch to Self Service; the state read stands.
    *app.mode.lock().unwrap() = "Self Service".to_string();
    assert_eq!(mode.as_deref(), Some("Admin"));
    // The path saved with it walks from an Admin account without a switch,
    // and from a Self Service one switches back first.
    let mut path = leave(json!({}));
    path.clicks = vec![css("#to-ss"), css("#leave")];
    path.mode = mode;
    let route = Route::new(&recipe(), path);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let mut notes = Vec::new();
    let out = go_to_module_noted(&mut d, &route, TripFrom::Elsewhere, &quick(), &mut notes).await;
    assert!(out.is_ok(), "{:?}", out.map_err(|f| f.for_dialog()));
    assert!(notes.is_empty(), "no switch for an account already in the starting mode: {notes:?}");
    // A dialog that cannot be read leaves no preferences.
    app.link_missing.store(true, Ordering::SeqCst);
    let (prefs, _) = read_start_state(&mut d, &recipe(), &quick()).await;
    assert_eq!(prefs, None);
}

/// The reads happen before listening starts, and not again at Stop.
#[test]
fn the_recording_reads_its_state_before_it_listens_and_not_at_stop() {
    let src = include_str!("../../src/commands/autorun_record.rs").replace(char::from(13), "");
    let start = &src[src.find("pub async fn auto_run_record_start").unwrap()..src.find("pub async fn auto_run_record_stop").unwrap()];
    let read = start.find("read_start_state(").expect("the start reads the state");
    let listen = start.find("listen(&mut cdp").expect("the recording listens");
    assert!(read < listen, "read after listening began");
    assert!(!start[listen..].contains("read_mode") && !start[listen..].contains("read_preferences"), "read again when it stops");
}

/// A re-record whose read failed keeps what the area held.
#[test]
fn a_re_recorded_area_keeps_values_a_failed_read_could_not_give() {
    let dir = tempfile::tempdir().unwrap();
    mapped_before(dir.path(), json!({ "mode": "Self Service", "preferences": { GROUP: false } }));
    let mut again = leave(json!({}));
    again.area = "Leave Apply".to_string();
    v2_lib::autorun::nav::keep_recorded_values(dir.path(), ORG, PROJECT, &mut again);
    assert_eq!(again.mode.as_deref(), Some("Self Service"));
    assert_eq!(again.preferences.get(GROUP), Some(&false));
    // A read that worked wins.
    let mut read = leave(json!({ GROUP: true }));
    read.area = "Leave Apply".to_string();
    read.mode = Some("Admin".to_string());
    v2_lib::autorun::nav::keep_recorded_values(dir.path(), ORG, PROJECT, &mut read);
    assert_eq!((read.mode.as_deref(), read.preferences.get(GROUP)), (Some("Admin"), Some(&true)));
}

// ---------------------------------------- a control read with the dialog closed

fn closed_recipe() -> SignInRecipe {
    let mut v = serde_json::to_value(recipe()).unwrap();
    v["menu_preferences"]["read_closed"] = json!(true);
    // The recipe's own value is what an unrecorded area must NOT be given.
    v["menu_preferences"]["settings"][0]["on"] = json!(false);
    serde_json::from_value(v).unwrap()
}

async fn closed_trip(d: &mut ScriptedDriver, preferences: Value) -> (Result<String, String>, Vec<String>) {
    let route = Route::new(&closed_recipe(), leave(preferences));
    let mut notes = Vec::new();
    let out = go_to_module_noted(d, &route, TripFrom::SignIn, &quick(), &mut notes).await;
    (out.map_err(|f| f.for_dialog()), notes)
}

#[tokio::test]
async fn read_closed_reads_a_matching_control_without_a_click() {
    let (mut d, app) = app(true);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.log(), vec!["click leave"]);
    assert!(d.holds.is_empty(), "{:?}", d.holds);
}

#[tokio::test]
async fn read_closed_opens_the_dialog_only_to_change() {
    let (mut d, app) = app(true);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: false })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned off")]);
    assert_eq!(
        app.log(),
        vec!["open userimg", "open prefslink", "click control", "click close", "click toggle", "click leave"]
    );
    assert_eq!(d.holds, vec![true, false]);
}

#[tokio::test]
async fn read_closed_leaves_an_area_with_no_value_alone() {
    let (mut d, app) = app(true);
    let (out, notes) = closed_trip(&mut d, json!({})).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.log(), vec!["click leave"]);
}

#[tokio::test]
async fn read_closed_says_nothing_when_the_control_is_not_there() {
    let (mut d, app) = app(true);
    app.control_missing.store(true, Ordering::SeqCst);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: false })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.log(), vec!["click leave"]);
}

#[tokio::test]
async fn read_closed_does_not_guess_between_two_openers() {
    let (mut d, app) = app(true);
    app.link_twice.store(true, Ordering::SeqCst);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: false })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()), "the trip goes on");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("menu preferences could not be checked: the preferences dialog would not open (click 2"), "{notes:?}");
    assert_eq!(app.count("click control"), 0, "{:?}", app.log());
    // What the first click opened is put away again.
    assert_eq!(app.count("open userimg"), 2, "{:?}", app.log());
}

#[tokio::test]
async fn read_closed_values_are_recorded_without_a_click() {
    use v2_lib::autorun::menu_setup::read_preferences;
    let prefs = closed_recipe().menu_preferences.unwrap();
    let (mut d, app) = app(true);
    let got = read_preferences(&mut d, &prefs, &quick()).await.unwrap();
    assert_eq!(got.get(GROUP), Some(&true));
    app.control_missing.store(true, Ordering::SeqCst);
    assert!(read_preferences(&mut d, &prefs, &quick()).await.unwrap().is_empty());
    assert!(app.log().is_empty(), "{:?}", app.log());
}

#[tokio::test]
async fn a_control_that_is_not_there_keeps_what_the_area_already_held() {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    save_recipe(dir.path(), ORG, PROJECT, &closed_recipe()).unwrap();
    mapped_before(dir.path(), json!({ "preferences": { GROUP: false } }));
    let (d, app) = app_at(true, "/hr/leave");
    app.control_missing.store(true, Ordering::SeqCst);
    let (status, said) = map_again(dir.path(), d).await;
    assert_eq!(status, 200, "{said}");
    let nav = load_nav(dir.path(), ORG, PROJECT).unwrap();
    assert_eq!(find_area(&nav, "leave apply").unwrap().preferences.get(GROUP), Some(&false), "{said}");
}

// ------------------------------------------ the application as it really is

fn closed_with_second_setting() -> SignInRecipe {
    let mut v = serde_json::to_value(closed_recipe()).unwrap();
    v["menu_preferences"]["settings"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Compact", "control": { "css": "#compact" }, "on": false }));
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn the_side_is_switched_before_the_preferences_are_matched() {
    let (mut d, app) = app(false);
    app.admin_only.store(true, Ordering::SeqCst);
    *app.mode.lock().unwrap() = "Self Service".to_string();
    let mut path = leave(json!({ GROUP: true }));
    path.mode = Some("Admin".to_string());
    let route = Route::new(&closed_recipe(), path);
    let mut notes = Vec::new();
    let out = go_to_module_noted(&mut d, &route, TripFrom::SignIn, &quick(), &mut notes).await;
    assert_eq!(out.map_err(|f| f.for_dialog()), Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec!["switched from Self Service to Admin mode".to_string(), format!("{GROUP} turned on")]);
    assert!(app.saved.load(Ordering::SeqCst), "the grouping was changed");
}

#[tokio::test]
async fn a_page_that_reloads_on_the_switch_needs_no_close() {
    let (mut d, app) = app(false);
    app.reloads_on_toggle.store(true, Ordering::SeqCst);
    let began = std::time::Instant::now();
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned on")]);
    assert_eq!(app.log(), vec!["open userimg", "open prefslink", "click control", "click toggle", "click leave"]);
    assert_eq!(d.holds, vec![true, false]);
    assert!(began.elapsed() < std::time::Duration::from_secs(2), "{:?}", began.elapsed());
}

#[tokio::test]
async fn a_reload_after_the_first_setting_does_not_lose_the_second() {
    let (mut d, app) = app(false);
    app.reloads_on_toggle.store(true, Ordering::SeqCst);
    let route = Route::new(&closed_with_second_setting(), leave(json!({ GROUP: true, "Compact": true })));
    let mut notes = Vec::new();
    let out = go_to_module_noted(&mut d, &route, TripFrom::SignIn, &quick(), &mut notes).await;
    assert_eq!(out.map_err(|f| f.for_dialog()), Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned on"), "Compact turned on".to_string()]);
    assert_eq!(
        app.log(),
        vec![
            "open userimg", "open prefslink", "click control", "click toggle",
            "open userimg", "open prefslink", "click compact", "click toggle", "click leave",
        ]
    );
    assert!(app.saved.load(Ordering::SeqCst) && app.compact_saved.load(Ordering::SeqCst));
    assert_eq!(d.holds, vec![true, false]);
}

#[tokio::test]
async fn a_control_already_right_once_the_dialog_is_open_is_not_clicked() {
    let (mut d, app) = app(true);
    app.off_until_opened.store(true, Ordering::SeqCst);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(app.log(), vec!["open userimg", "open prefslink", "click close", "click leave"]);
    assert!(app.saved.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_control_is_read_only_once_the_document_is_ready() {
    use v2_lib::autorun::menu_setup::read_preferences;
    let (mut d, app) = app(true);
    app.loading.store(3, Ordering::SeqCst);
    let (_, notes) = closed_trip(&mut d, json!({ GROUP: false })).await;
    assert_eq!(notes, vec![format!("{GROUP} turned off")]);
    app.loading.store(3, Ordering::SeqCst);
    let got = read_preferences(&mut d, &closed_recipe().menu_preferences.unwrap(), &quick()).await.unwrap();
    assert_eq!(got.get(GROUP), Some(&false));
    app.saved.store(true, Ordering::SeqCst);
    let (mut d, app) = app_at(true, "/");
    app.loading.store(3, Ordering::SeqCst);
    let got = read_preferences(&mut d, &closed_recipe().menu_preferences.unwrap(), &quick()).await.unwrap();
    assert_eq!(got.get(GROUP), Some(&true), "read once ready, not while it is drawn unset");
}

#[tokio::test]
async fn a_dialog_that_will_not_close_is_cleared_by_loading_home() {
    let (mut d, app) = app(false);
    app.close_missing.store(true, Ordering::SeqCst);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()), "the trip goes on");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("menu preferences could not be checked: the preferences dialog would not close"), "{notes:?}");
    let log = app.log();
    let changed = log.iter().position(|l| l == "click control").expect("changed");
    let loaded = log.iter().position(|l| l == "load").expect("home was loaded afresh");
    let walked = log.iter().position(|l| l == "click leave").expect("walked");
    assert!(changed < loaded && loaded < walked, "{log:?}");
    assert_eq!(d.holds, vec![true, false]);
}

// --------------------------------------------- a side the built-in filled in

#[tokio::test]
async fn a_mode_unknown_to_the_filled_in_modes_is_as_no_mode() {
    use v2_lib::autorun::menu_setup::match_mode;
    use v2_lib::autorun::nav::Home;
    use v2_lib::autorun::recipe::{builtin_recipe, load_effective_recipe};
    let dir = tempfile::tempdir().unwrap();
    let mut v = serde_json::to_value(recipe()).unwrap();
    v["signed_in"] = serde_json::to_value(builtin_recipe().signed_in).unwrap();
    v.as_object_mut().unwrap().remove("modes");
    save_recipe(dir.path(), ORG, PROJECT, &serde_json::from_value(v).unwrap()).unwrap();
    let (mut d, _app) = app(false);

    // Modes the saved recipe lacked.
    let filled = load_effective_recipe(dir.path(), ORG, PROJECT).unwrap();
    assert!(!filled.modes.is_empty());
    assert_eq!(match_mode(&mut d, &Home::of(&filled), Some("Manager"), &quick()).await, Ok(None));

    // The same with no saved recipe at all.
    let mut env = v2_lib::environments::active(dir.path()).unwrap();
    env.start_url = "https://hr.example.internal/".into();
    let known = vec![env.db_id.clone()];
    v2_lib::environments::save_env(dir.path(), env, &known).unwrap();
    let built = load_effective_recipe(dir.path(), ORG, "Other").unwrap();
    assert_eq!(match_mode(&mut d, &Home::of(&built), Some("Manager"), &quick()).await, Ok(None));
}

/// A page that will not take the sentinel says nothing about a reload: the
/// drawer is closed as usual, never left open as "reloaded".
#[tokio::test]
async fn a_sentinel_that_cannot_be_set_closes_the_drawer() {
    let (mut d, app) = app(false);
    app.no_sentinel.store(true, Ordering::SeqCst);
    let (out, notes) = closed_trip(&mut d, json!({ GROUP: true })).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(notes, vec![format!("{GROUP} turned on")]);
    assert_eq!(app.count("click close"), 1, "{:?}", app.log());
    assert!(app.saved.load(Ordering::SeqCst));
}

/// A reload that arrives while the close is being clicked is the drawer
/// closed, and the click does not wait out an action's whole time.
#[tokio::test]
async fn a_close_click_meeting_a_late_reload_does_not_wait_an_actions_whole_time() {
    let (mut d, app) = app(false);
    app.late_reload.store(true, Ordering::SeqCst);
    let route = Route::new(&closed_recipe(), leave(json!({ GROUP: true })));
    let timing = v2_lib::browser::timing::Timing { action_ms: 12_000, ..quick() };
    let mut notes = Vec::new();
    let began = std::time::Instant::now();
    let out = go_to_module_noted(&mut d, &route, TripFrom::SignIn, &timing, &mut notes).await;
    assert_eq!(out.map_err(|f| f.for_dialog()), Ok("/hr/leave".to_string()));
    assert!(began.elapsed() < std::time::Duration::from_secs(8), "{:?}", began.elapsed());
}

// ------------------------------- the page's requests around a switch of sides

/// Requests in flight until `until`, and still ever since.
fn busy_until(d: &mut ScriptedDriver, until: Arc<Mutex<Option<Instant>>>) {
    d.quiet = Some(Arc::new(move |_| match *until.lock().unwrap() {
        Some(end) if Instant::now() < end => NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) },
        Some(end) => NetQuiet { in_flight: 0, since_change: Some(end.elapsed()) },
        None => NetQuiet { in_flight: 0, since_change: None },
    }));
}

/// Longer than a click's own wait for the page (`SETTLE_CAP`).
const SLOW: Duration = Duration::from_secs(4);

/// `quick`, with the time a switch of sides may wait for the page's requests
/// (no longer than `nav_ms`).
fn patient(nav_ms: u64) -> Timing {
    Timing { nav_ms, ..quick() }
}

async fn trip_timed(d: &mut ScriptedDriver, recipe: &SignInRecipe, mode: &str, timing: &Timing) -> Result<String, String> {
    let mut path = leave(json!({}));
    path.mode = Some(mode.to_string());
    let route = Route::new(recipe, path);
    go_to_module_noted(d, &route, TripFrom::Elsewhere, timing, &mut Vec::new()).await.map_err(|f| f.for_dialog())
}

#[tokio::test]
async fn the_switch_waits_for_a_request_in_flight_before_it_is_clicked() {
    let (d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let until = Arc::new(Mutex::new(Some(Instant::now() + SLOW)));
    let clicked = Arc::new(Mutex::new(None));
    let (at, probed) = (clicked.clone(), app.probed.clone());
    let mut d = d.answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && *probed.lock().unwrap() == "css:#to-ss" {
            at.lock().unwrap().get_or_insert(Instant::now());
        }
        None
    });
    busy_until(&mut d, until.clone());
    let out = trip_timed(&mut d, &recipe(), "Self Service", &patient(10_000)).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    let clicked = clicked.lock().unwrap().expect("the switch was clicked");
    let ended = until.lock().unwrap().unwrap();
    assert!(clicked >= ended, "clicked {:?} before the request ended", ended - clicked);
}

#[tokio::test]
async fn nothing_navigates_until_the_new_sides_requests_have_ended() {
    let (d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let until = Arc::new(Mutex::new(None));
    let went = Arc::new(Mutex::new(None));
    let (busy, at, probed) = (until.clone(), went.clone(), app.probed.clone());
    let mut d = d.answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && *probed.lock().unwrap() == "css:#to-ss" {
            busy.lock().unwrap().get_or_insert(Instant::now() + SLOW);
        }
        if method == "Page.navigate" && busy.lock().unwrap().is_some() {
            at.lock().unwrap().get_or_insert(Instant::now());
        }
        None
    });
    busy_until(&mut d, until.clone());
    let out = trip_timed(&mut d, &recipe(), "Self Service", &patient(10_000)).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    let went = went.lock().unwrap().expect("the home page was loaded after the switch");
    let ended = until.lock().unwrap().unwrap();
    assert!(went >= ended, "navigated {:?} before the request ended", ended - went);
}

#[tokio::test]
async fn a_page_that_never_goes_quiet_is_switched_all_the_same() {
    let _tail = crate::serial::log_tail();
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    d.quiet = Some(Arc::new(|_| NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) }));
    let out = trip_timed(&mut d, &recipe(), "Self Service", &patient(300)).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(app.count("switch Self Service"), 1, "{:?}", app.log());
    let said: Vec<String> = v2_lib::applog::recent(500).iter().map(|l| format!("{l:?}")).collect();
    for when in ["before the switch of sides", "after the switch of sides"] {
        assert!(said.iter().any(|l| l.contains("had not settled") && l.contains(when)), "no line {when}");
    }
}

/// The page stays busy, and Stop is pressed half a second into the wait that
/// begins once `from` says so. How long the whole trip took.
async fn trip_stopped_in_a_wait(after_the_click: bool) -> Duration {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let (press, probed) = (stop.clone(), app.probed.clone());
    let since = Mutex::new(None::<Instant>);
    d.quiet = Some(Arc::new(move |_| {
        // Busy from the start, or only from the switch's click.
        if after_the_click && *probed.lock().unwrap() != "css:#to-ss" {
            return NetQuiet { in_flight: 0, since_change: None };
        }
        if since.lock().unwrap().get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(500) {
            press.store(true, Ordering::SeqCst);
        }
        NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) }
    }));
    let mut path = leave(json!({}));
    path.mode = Some("Self Service".to_string());
    let route = Route::new(&recipe(), path);
    let began = Instant::now();
    let _ = v2_lib::autorun::nav::go_to_module_stoppable(
        &mut d,
        &route,
        TripFrom::Elsewhere,
        &patient(60_000),
        Some(&stop),
        &mut Vec::new(),
    )
    .await;
    assert!(stop.load(Ordering::SeqCst), "Stop was never pressed");
    assert_eq!(app.count("switch Self Service"), 1, "{:?}", app.log());
    began.elapsed()
}

// Each click still has its own two seconds; neither wait of twenty does.

#[tokio::test]
async fn a_stop_during_the_wait_before_a_switch_ends_it() {
    let took = trip_stopped_in_a_wait(false).await;
    assert!(took < Duration::from_secs(15), "{took:?}");
}

#[tokio::test]
async fn a_stop_during_the_wait_after_a_switch_ends_it() {
    let took = trip_stopped_in_a_wait(true).await;
    assert!(took < Duration::from_secs(15), "{took:?}");
}

#[tokio::test]
async fn only_the_wait_before_the_click_counts_a_request_to_the_side_cap() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (ages, probed) = (asked.clone(), app.probed.clone());
    d.quiet = Some(Arc::new(move |age| {
        ages.lock().unwrap().push((*probed.lock().unwrap() == "css:#to-ss", age));
        NetQuiet { in_flight: 0, since_change: None }
    }));
    let route = Route::new(&recipe(), leave(json!({})));
    let out = match_mode(&mut d, &route.home, Some("Self Service"), &patient(60_000)).await;
    assert!(matches!(out, Ok(Some(_))), "{out:?}");
    let asked = asked.lock().unwrap();
    assert!(asked.contains(&(false, SIDE_SETTLE_CAP)), "{asked:?}");
    let after: Vec<Duration> = asked.iter().filter(|(clicked, _)| *clicked).map(|(_, age)| *age).collect();
    assert!(!after.is_empty() && after.iter().all(|age| *age == LONG_LIVED), "{after:?}");
}

/// A request too old to count, though never answered: the switch goes on,
/// and the log says so.
#[tokio::test]
async fn a_request_still_unanswered_at_the_switch_is_said_in_the_log() {
    let _tail = crate::serial::log_tail();
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    d.quiet = Some(Arc::new(|age| NetQuiet { in_flight: usize::from(age > SIDE_SETTLE_CAP), since_change: None }));
    let route = Route::new(&recipe(), leave(json!({})));
    let out = match_mode(&mut d, &route.home, Some("Self Service"), &patient(60_000)).await;
    assert!(matches!(out, Ok(Some(_))), "{out:?}");
    let said: Vec<String> = v2_lib::applog::recent(500).iter().map(|l| format!("{l:?}")).collect();
    assert!(said.iter().any(|l| l.contains("still unanswered") && l.contains("before the switch of sides")), "{said:?}");
}

/// A real record: a request fourteen seconds old is still waited for before a
/// switch, and is a stream to a click.
#[test]
fn a_fourteen_second_old_request_counts_for_the_side_cap_only() {
    let mut record = NetRecord::default();
    record.observe(&Event {
        method: "Network.requestWillBeSent".into(),
        params: json!({ "requestId": "1", "type": "XHR", "request": { "method": "GET", "url": "https://hr.example.internal/slow" } }),
    });
    let later = std::time::Instant::now() + Duration::from_secs(14);
    assert_eq!(record.quiet_for(later, SIDE_SETTLE_CAP).in_flight, 1);
    assert_eq!(record.quiet(later).in_flight, 0);
}

#[tokio::test]
async fn a_dialog_does_not_end_the_wait_before_a_switch() {
    let (d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let until = Arc::new(Mutex::new(Some(Instant::now() + SLOW)));
    let clicked = Arc::new(Mutex::new(None));
    let (at, probed) = (clicked.clone(), app.probed.clone());
    let mut d = d.answering_first(move |method, params| {
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" && *probed.lock().unwrap() == "css:#to-ss" {
            at.lock().unwrap().get_or_insert(Instant::now());
        }
        None
    });
    busy_until(&mut d, until.clone());
    let closes = Instant::now() + Duration::from_millis(600);
    d.dialog_up = Some(Arc::new(move || Instant::now() < closes));
    let out = trip_timed(&mut d, &recipe(), "Self Service", &patient(10_000)).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    let clicked = clicked.lock().unwrap().expect("the switch was clicked");
    let ended = until.lock().unwrap().unwrap();
    assert!(clicked >= ended, "clicked {:?} before the request ended", ended - clicked);
}

/// One cap for the whole wait, and a click's own wait still ends on a dialog.
#[tokio::test]
async fn a_dialog_that_stays_ends_a_side_wait_at_its_cap_and_a_clicks_at_once() {
    let mut d = ScriptedDriver::new(|_, _| Ok(json!({})));
    d.quiet = Some(Arc::new(|_| NetQuiet { in_flight: 0, since_change: None }));
    d.dialog_up = Some(Arc::new(|| true));
    assert_eq!(settle(&mut d, &quick()).await, Duration::ZERO);
    let wanted = SettleFor { longest: Duration::from_millis(700), long_lived: LONG_LIVED, past_dialogs: true, stop: None };
    let (ended, waited) = settle_within(&mut d, &quick(), wanted).await;
    assert_eq!(ended, Settled::Capped);
    assert!(waited >= Duration::from_millis(700) && waited < Duration::from_secs(2), "{waited:?}");
    assert!(d.deadline_was_cleared());
}

#[tokio::test]
async fn an_account_already_on_the_side_waits_for_nothing() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    d.quiet = Some(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) }
    }));
    let route = Route::new(&recipe(), leave(json!({})));
    // On the side already, an area with no side, and an account with only one.
    assert_eq!(match_mode(&mut d, &route.home, Some("Admin"), &patient(10_000)).await, Ok(None));
    assert_eq!(match_mode(&mut d, &route.home, None, &patient(10_000)).await, Ok(None));
    app.mode.lock().unwrap().clear();
    assert_eq!(match_mode(&mut d, &route.home, Some("Self Service"), &patient(10_000)).await, Ok(None));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(!d.calls.iter().any(|(m, p)| m.starts_with("Input.") || p["expression"] == "1"), "{:?}", d.methods());
}

#[tokio::test]
async fn a_message_that_arrives_while_waiting_is_closed_before_the_switch() {
    let (d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    let up = Arc::new(AtomicBool::new(false));
    let closed_first = Arc::new(Mutex::new(Vec::new()));
    let (box_up, order, probed) = (up.clone(), closed_first.clone(), app.probed.clone());
    let mut css = String::new();
    let mut d = d.answering_first(move |method, params| {
        if let Some(sel) = params["arguments"][0]["value"].as_str() {
            css = sel.to_string();
        }
        if method == "Runtime.getProperties" && css.starts_with("#box") && !box_up.load(Ordering::SeqCst) {
            return Some(Ok(json!({ "result": [] })));
        }
        if method == "Input.dispatchMouseEvent" && params["type"] == "mouseReleased" {
            match probed.lock().unwrap().as_str() {
                "css:#box-close" => {
                    box_up.store(false, Ordering::SeqCst);
                    order.lock().unwrap().push("close box");
                }
                "css:#to-ss" => order.lock().unwrap().push("switch"),
                _ => {}
            }
        }
        None
    });
    // The page's last request ends and leaves its error box behind.
    let (arrives, box_up) = (Instant::now() + Duration::from_millis(500), up.clone());
    let came = AtomicBool::new(false);
    d.quiet = Some(Arc::new(move |_| {
        if Instant::now() < arrives {
            return NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) };
        }
        if !came.swap(true, Ordering::SeqCst) {
            box_up.store(true, Ordering::SeqCst);
        }
        NetQuiet { in_flight: 0, since_change: None }
    }));
    let mut with_box = recipe();
    with_box.close_when_shown =
        vec![serde_json::from_value(json!({ "name": "error box", "shown": { "css": "#box" }, "close": { "css": "#box-close" } })).unwrap()];
    let out = trip_timed(&mut d, &with_box, "Self Service", &patient(10_000)).await;
    assert_eq!(out, Ok("/hr/leave".to_string()));
    assert_eq!(*closed_first.lock().unwrap(), vec!["close box", "switch"]);
}

#[tokio::test]
async fn a_save_sent_while_waiting_before_the_switch_is_still_stopped() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    d.honour_hold = true;
    d.call("Fetch.enable", json!({})).await.unwrap();
    // The page posts while it is waited for, before the switch is clicked.
    let probed = app.probed.clone();
    d.saves_when.push((
        Box::new(move |method, params| {
            method == "Runtime.evaluate" && params["expression"] == "1" && *probed.lock().unwrap() != "css:#to-ss"
        }),
        "POST".to_string(),
        "https://hr.example.internal/User/PageLoaded".to_string(),
    ));
    d.quiet = Some(Arc::new(|_| NetQuiet { in_flight: 0, since_change: None }));
    let route = Route::new(&recipe(), leave(json!({})));
    let out = match_mode(&mut d, &route.home, Some("Self Service"), &patient(10_000)).await;
    assert!(matches!(out, Ok(Some(_))), "{out:?}");
    assert_eq!(d.saves_stopped.len(), 1, "the hold let the page's own save through");
    assert_eq!(d.holds, vec![true, false]);
}

/// The hold is given back before the wait that follows the switch: what the
/// new page sends then is its own, not the switch's.
#[tokio::test]
async fn the_wait_after_the_switch_is_outside_the_hold() {
    let (mut d, app) = app(false);
    *app.mode.lock().unwrap() = "Admin".to_string();
    d.honour_hold = true;
    d.call("Fetch.enable", json!({})).await.unwrap();
    d.quiet = Some(Arc::new(|_| NetQuiet { in_flight: 0, since_change: None }));
    let mut looks = 0;
    let probed = app.probed.clone();
    // The first look after the switch was clicked that is a wait's own.
    d.saves_when.push((
        Box::new(move |method, params| {
            let clicked = *probed.lock().unwrap() == "css:#to-ss";
            if method == "Runtime.evaluate" && params["expression"] == "1" && clicked {
                looks += 1;
            }
            looks == 1
        }),
        "POST".to_string(),
        "https://hr.example.internal/User/PageLoaded".to_string(),
    ));
    let route = Route::new(&recipe(), leave(json!({})));
    let out = match_mode(&mut d, &route.home, Some("Self Service"), &patient(10_000)).await;
    assert!(matches!(out, Ok(Some(_))), "{out:?}");
    assert_eq!(d.saves_stopped.len(), 1, "the wait after the switch was held");
}

#[tokio::test]
async fn a_click_and_a_switch_have_their_own_caps() {
    assert_eq!(SETTLE_CAP, Duration::from_secs(2));
    assert_eq!(side_settle_cap(&Timing::default()), Duration::from_secs(20));
    assert_eq!(side_settle_cap(&quick()), Duration::from_millis(quick().nav_ms));
    let mut d = ScriptedDriver::new(|_, _| Ok(json!({})));
    d.quiet = Some(Arc::new(|_| NetQuiet { in_flight: 1, since_change: Some(Duration::ZERO) }));
    let waited = settle(&mut d, &quick()).await;
    assert!(waited >= SETTLE_CAP && waited < SETTLE_CAP + Duration::from_secs(1), "{waited:?}");
    assert!(d.deadline_was_cleared());
}
