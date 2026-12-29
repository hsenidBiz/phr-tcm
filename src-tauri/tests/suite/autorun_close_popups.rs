//! A project's known pop-ups (`close_when_shown` in its sign-in recipe):
//! closed by the runner, with one look and no wait, right before every
//! action that touches the page - so no script has to guard a click near
//! the bottom of PeoplesHR's pages against its cookie banner. Runs, tries
//! and replays all reach it through the same step loop (`run_step_in_run`).

use crate::common;

use common::{quick, ScriptedDriver};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use v2_lib::autorun::recipe::{builtin_recipe, save_recipe, SignInRecipe};
use v2_lib::autorun::runner::run_step;
use v2_lib::autorun::StepScript;
use v2_lib::browser::actions::Action;
use v2_lib::browser::input::COVERED_BY;

fn recipe(v: serde_json::Value) -> SignInRecipe {
    serde_json::from_value(v).expect("the test wrote an unparseable recipe")
}

fn cookie_banner() -> serde_json::Value {
    json!({ "name": "cookie banner", "shown": { "css": "#cookieBanner.show" }, "close": { "css": "#btnCookieClose" } })
}

fn with_popups(popups: serde_json::Value) -> serde_json::Value {
    json!({
        "start_url": "https://hr.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#login" } } ],
        "signed_in": { "css": "#marker" },
        "close_when_shown": popups
    })
}

fn refusal(popups: serde_json::Value) -> String {
    recipe(with_popups(popups)).validate().expect_err("this pop-up list should have been refused")
}

fn action(v: serde_json::Value) -> Action {
    serde_json::from_value(v).expect("the test wrote an action that does not parse")
}

fn step(actions: Vec<Action>) -> StepScript {
    StepScript { step_number: 1, actions, unchecked: None, cleanup: false, because: Vec::new(), by_auto_run: false }
}

// ---------------------------------------------------------------- the recipe

#[test]
fn close_when_shown_parses_round_trips_and_is_optional() {
    let r = recipe(with_popups(json!([cookie_banner()])));
    assert_eq!(r.validate(), Ok(()));
    assert_eq!(r.close_when_shown.len(), 1);
    assert_eq!(r.close_when_shown[0].name, "cookie banner");
    let out = serde_json::to_value(&r).unwrap();
    assert_eq!(out["close_when_shown"], json!([cookie_banner()]), "it goes back out as written");

    let mut none = with_popups(json!([]));
    none.as_object_mut().unwrap().remove("close_when_shown");
    let r = recipe(none);
    assert!(r.close_when_shown.is_empty());
    assert!(serde_json::to_value(&r).unwrap().get("close_when_shown").is_none(), "an empty list is not written");
}

#[test]
fn an_entry_with_an_unknown_field_is_refused_as_it_is_read() {
    let mut entry = cookie_banner();
    entry["accept"] = json!({ "css": "#btnCookieAccept" });
    let err = serde_json::from_value::<SignInRecipe>(with_popups(json!([entry]))).unwrap_err().to_string();
    assert!(err.contains("accept"), "{err}");
}

#[test]
fn an_entry_needs_a_name_and_two_good_selectors() {
    let mut nameless = cookie_banner();
    nameless["name"] = json!("  ");
    assert_eq!(
        refusal(json!([nameless])),
        "close_when_shown 1: give the pop-up a short name, such as \"cookie banner\" - a step that closed it says \"closed the cookie banner\""
    );

    let mut empty_shown = cookie_banner();
    empty_shown["shown"] = json!({ "css": "" });
    let err = refusal(json!([cookie_banner(), empty_shown]));
    assert!(err.starts_with("close_when_shown 2 (cookie banner): \"shown\" - "), "{err}");

    let mut empty_close = cookie_banner();
    empty_close["close"] = json!("");
    assert_eq!(
        refusal(json!([empty_close])),
        "close_when_shown 1 (cookie banner): \"close\" - a selector is empty"
    );

    let mut list = cookie_banner();
    list["close"] = json!([]);
    assert_eq!(refusal(json!([list])), "close_when_shown 1 (cookie banner): \"close\" - a locator list is empty");
}

#[test]
fn a_placeholder_in_an_entry_is_refused() {
    let mut entry = cookie_banner();
    entry["close"] = json!({ "css": "#{{username}}" });
    assert_eq!(
        refusal(json!([entry])),
        "close_when_shown 1 (cookie banner): {{username}} and {{password}} are filled in for the recipe's own steps only - here they would be typed as they are"
    );
}

/// PeoplesHR's banner: shown while it has `show`, closed with its x -
/// never Accept All, so a run records no consent.
#[test]
fn the_built_in_recipe_closes_the_peopleshr_cookie_banner() {
    let r = builtin_recipe();
    assert_eq!(serde_json::to_value(&r.close_when_shown[0]).unwrap(), cookie_banner());
    let all = serde_json::to_string(&r).unwrap();
    assert!(!all.contains("Accept"), "{all}");
}

/// The one other thing it closes is PeoplesHR's own error message, told apart
/// from every other message box by its text - and closed only by its own
/// button, never by another box's OK.
#[test]
fn the_built_in_recipe_closes_only_the_page_load_error_message() {
    let r = builtin_recipe();
    assert_eq!(r.close_when_shown.len(), 2);
    let p = &r.close_when_shown[1];
    assert_eq!(p.name, "page load error");
    assert!(p.error);
    assert_eq!(p.shown.describe(), ".bootbox.bootbox-alert holding \"while loading the page\"");
    assert_eq!(p.close.describe(), ".bootbox-accept in .bootbox.bootbox-alert holding \"while loading the page\"");
    assert!(!r.close_when_shown[0].error);
}

// ---------------------------------------------------------------- the runner

/// What the fake page saw: every click by the locator it was aimed at, and
/// every locator looked up, in order.
struct Seen {
    clicks: Arc<Mutex<Vec<String>>>,
    looks: Arc<Mutex<Vec<String>>>,
    banner: Arc<AtomicBool>,
}

impl Seen {
    fn clicks(&self) -> Vec<String> {
        self.clicks.lock().unwrap().clone()
    }
    fn looks_for(&self, css: &str) -> usize {
        self.looks.lock().unwrap().iter().filter(|s| *s == css).count()
    }
}

/// A page with PeoplesHR's cookie banner: `#cookieBanner.show` while it is
/// up, and while it is up every other element is covered by it, the way a
/// real browser's hit test says so. Clicking `#btnCookieClose` takes it
/// down - when `close_works`; otherwise the x is not there at all.
/// `#missing` is never on the page. Every other css locator is.
fn banner_page(banner_up: bool, close_works: bool) -> (ScriptedDriver, Seen) {
    let banner = Arc::new(AtomicBool::new(banner_up));
    let clicks = Arc::new(Mutex::new(Vec::<String>::new()));
    let looks = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Seen { clicks: clicks.clone(), looks: looks.clone(), banner: banner.clone() };
    let mut last = String::new();
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let up = banner.load(Ordering::SeqCst);
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => {
                let mut probe = common::ready_probe();
                if up && last != "#btnCookieClose" {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div#cookieBanner.cookie-banner.show");
                }
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && params["objectId"] == "doc" => {
                last = params["arguments"][0]["value"].as_str().unwrap().to_string();
                looks.lock().unwrap().push(last.clone());
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let there = match last.as_str() {
                    "#cookieBanner.show" => up,
                    "#btnCookieClose" => up && close_works,
                    "#missing" | ".bootbox.bootbox-alert" => false,
                    _ => true,
                };
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": "el" } })] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                clicks.lock().unwrap().push(last.clone());
                if last == "#btnCookieClose" {
                    banner.store(false, Ordering::SeqCst);
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    (d, seen)
}

fn project_with_banner() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    save_recipe(dir.path(), "Acme", "Web", &recipe(with_popups(json!([cookie_banner()])))).unwrap();
    dir
}

#[tokio::test]
async fn a_shown_banner_is_closed_before_a_click_and_the_step_says_so() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(true, true);
    let mut acc: Option<String> = None;
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![save]), &quick(), &mut acc).await.unwrap();
    assert!(out[0].ok, "{:?}", out[0]);
    assert_eq!(seen.clicks(), vec!["#btnCookieClose".to_string(), "#save".to_string()]);
    assert_eq!(out[0].detail, "clicked #save (closed the cookie banner first)");
    assert!(!seen.banner.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_fill_is_cleared_of_the_banner_too() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(true, true);
    let mut acc: Option<String> = None;
    let fill = action(json!({ "kind": "fill", "selector": { "css": "#name" }, "value": "FY2026" }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![fill]), &quick(), &mut acc).await.unwrap();
    assert!(out[0].ok, "{:?}", out[0]);
    assert!(out[0].detail.ends_with("(closed the cookie banner first)"), "{}", out[0].detail);
    assert_eq!(seen.clicks(), vec!["#btnCookieClose".to_string()]);
}

#[tokio::test]
async fn with_nothing_shown_the_check_is_one_look_and_nothing_more() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(false, true);
    let mut acc: Option<String> = None;
    let a = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let b = action(json!({ "kind": "click", "selector": { "css": "#next" } }));
    let began = std::time::Instant::now();
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![a, b]), &quick(), &mut acc).await.unwrap();
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    assert_eq!(out[0].detail, "clicked #save", "no note when nothing was closed");
    assert_eq!(seen.looks_for("#cookieBanner.show"), 2, "one look per action - never a wait that polls");
    assert_eq!(seen.looks_for("#btnCookieClose"), 0);
    assert_eq!(seen.clicks(), vec!["#save".to_string(), "#next".to_string()]);
    assert!(began.elapsed() < std::time::Duration::from_millis(400), "took {:?}", began.elapsed());
}

#[tokio::test]
async fn checks_and_waits_never_close_anything() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(true, true);
    let mut acc: Option<String> = None;
    let seen_banner = action(json!({ "kind": "expect_visible", "selector": { "css": "#cookieBanner.show" } }));
    let wait = action(json!({ "kind": "wait_for", "selector": { "css": "#save" }, "timeout_ms": 200 }));
    let out =
        run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![seen_banner, wait]), &quick(), &mut acc).await.unwrap();
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    assert!(seen.clicks().is_empty());
    assert!(seen.banner.load(Ordering::SeqCst), "a check looks at the page as it is");
}

#[tokio::test]
async fn a_close_that_fails_leaves_the_actions_own_failure_and_says_so() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(true, false);
    let mut acc: Option<String> = None;
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![save]), &quick(), &mut acc).await.unwrap();
    assert!(!out[0].ok, "{:?}", out[0]);
    assert!(
        out[0].detail.contains(&format!("{COVERED_BY}div#cookieBanner.cookie-banner.show")),
        "the covered-by failure stands: {}",
        out[0].detail
    );
    assert!(out[0].detail.contains("(the cookie banner was showing and could not be closed: "), "{}", out[0].detail);
    assert!(seen.clicks().is_empty());
    // The one look.
    assert_eq!(seen.looks_for("#cookieBanner.show"), 1, "one check, no retry");
}

/// A script written before the runner did this still guards the banner
/// itself: the guarded click on the x is what closes it, and passes.
#[tokio::test]
async fn an_old_guard_on_the_close_control_stays_harmless() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_page(true, true);
    let mut acc: Option<String> = None;
    let guard = action(json!({ "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 200,
                               "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] }));
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![guard, save]), &quick(), &mut acc).await.unwrap();
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    assert_eq!(seen.clicks(), vec!["#btnCookieClose".to_string(), "#save".to_string()]);
    assert_eq!(out[1].detail, "clicked #save");
}

/// PeoplesHR's banner as tool errors #31, #34 and #71 met it: closing it
/// leaves its x in the page, moved outside the visible part of it. The x
/// is still drawn by the plain visibility rule, but a click's probe finds
/// it off the page (`onscreen: false`), as `SHOWN_JS` does. Every other
/// css locator is there, and covered while the banner is up.
fn banner_that_moves_off_the_page() -> (ScriptedDriver, Seen) {
    let banner = Arc::new(AtomicBool::new(true));
    let clicks = Arc::new(Mutex::new(Vec::<String>::new()));
    let looks = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Seen { clicks: clicks.clone(), looks: looks.clone(), banner: banner.clone() };
    let mut last = String::new();
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let up = banner.load(Ordering::SeqCst);
        let off = !up && last == "#btnCookieClose";
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => {
                let mut probe = common::ready_probe();
                if off {
                    probe["onscreen"] = json!(false);
                    probe["hit"] = json!(false);
                } else if up && last != "#btnCookieClose" {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div#cookieBanner.cookie-banner.show");
                }
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::SHOWN_JS => json!({ "result": { "value": !off } }),
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && params["objectId"] == "doc" => {
                last = params["arguments"][0]["value"].as_str().unwrap().to_string();
                looks.lock().unwrap().push(last.clone());
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let there = last != "#cookieBanner.show" || up;
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": "el" } })] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                clicks.lock().unwrap().push(last.clone());
                if last == "#btnCookieClose" {
                    banner.store(false, Ordering::SeqCst);
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    (d, seen)
}

/// Tool errors #31, #34, #71: the runner closes the banner before the
/// step's first click, so a guard on its x later in the step meets a
/// closed banner. The x left in the page outside the visible part of it is
/// not shown: the guard is skipped and the step carries on, where its
/// click used to wait 15 s and fail the step.
#[tokio::test]
async fn a_guard_on_a_banner_the_runner_already_closed_is_skipped() {
    let dir = project_with_banner();
    let (mut d, seen) = banner_that_moves_off_the_page();
    let mut acc: Option<String> = None;
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let guard = action(json!({ "kind": "when_visible", "selector": { "css": "#btnCookieClose" }, "within_ms": 200,
                               "then": [ { "kind": "click", "selector": { "css": "#btnCookieClose" } } ] }));
    let next = action(json!({ "kind": "click", "selector": { "css": "#next" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![save, guard, next]), &quick(), &mut acc).await.unwrap();
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    assert_eq!(out[0].detail, "clicked #save (closed the cookie banner first)");
    assert_eq!(out[1].detail, format!("#btnCookieClose {}", v2_lib::browser::actions::NOT_SHOWN));
    assert_eq!(out[2].detail, "clicked #next");
    assert_eq!(seen.clicks(), vec!["#btnCookieClose".to_string(), "#save".to_string(), "#next".to_string()]);
}

#[tokio::test]
async fn a_project_with_no_list_closes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut plain = with_popups(json!([]));
    plain.as_object_mut().unwrap().remove("close_when_shown");
    save_recipe(dir.path(), "Acme", "Web", &recipe(plain)).unwrap();
    let (mut d, seen) = banner_page(true, true);
    let mut acc: Option<String> = None;
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![save]), &quick(), &mut acc).await.unwrap();
    assert!(!out[0].ok && out[0].detail.contains(COVERED_BY), "{:?}", out[0]);
    assert_eq!(seen.looks_for("#cookieBanner.show"), 0);
}

// ------------------------------------------------- a discovery's first look

/// `banner_page` whose banner comes up only on the `nth` look at it (a
/// banner that appears a moment after the page), closes with `#btnCookieClose`,
/// and is never up again once closed.
fn late_banner_page(nth: usize) -> (ScriptedDriver, Seen) {
    let banner = Arc::new(AtomicBool::new(false));
    let closed = Arc::new(AtomicBool::new(false));
    let clicks = Arc::new(Mutex::new(Vec::<String>::new()));
    let looks = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Seen { clicks: clicks.clone(), looks: looks.clone(), banner: banner.clone() };
    let mut last = String::new();
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => {
                json!({ "result": { "value": common::ready_probe() } })
            }
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS
                    || f == v2_lib::browser::input::SHOWN_JS
                    || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && params["objectId"] == "doc" => {
                last = params["arguments"][0]["value"].as_str().unwrap().to_string();
                let mut l = looks.lock().unwrap();
                l.push(last.clone());
                if last == "#cookieBanner.show" && !closed.load(Ordering::SeqCst) {
                    let n = l.iter().filter(|s| *s == "#cookieBanner.show").count();
                    banner.store(n >= nth, Ordering::SeqCst);
                }
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let there = match last.as_str() {
                    "#cookieBanner.show" | "#btnCookieClose" => banner.load(Ordering::SeqCst),
                    _ => true,
                };
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": "el" } })] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                clicks.lock().unwrap().push(last.clone());
                if last == "#btnCookieClose" {
                    banner.store(false, Ordering::SeqCst);
                    closed.store(true, Ordering::SeqCst);
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    (d, seen)
}

/// A banner that comes up a few looks in is waited for and closed with its
/// own x, and nothing else is clicked.
#[tokio::test]
async fn a_banner_that_comes_up_late_is_closed_within_the_wait_and_nothing_else_is_clicked() {
    use v2_lib::autorun::popups::close_shown_within;
    let (mut d, seen) = late_banner_page(3);
    let r = recipe(with_popups(json!([cookie_banner()])));
    let closed = close_shown_within(&mut d, &r, 3_000, &quick()).await;
    assert_eq!(closed, 1);
    assert_eq!(seen.clicks(), vec!["#btnCookieClose".to_string()]);
    assert!(seen.looks_for("#cookieBanner.show") >= 3);
}

/// With no banner, the wait ends at its limit, clicks nothing, and reports 0;
/// a wait of 0 is one look.
#[tokio::test]
async fn with_no_banner_up_nothing_is_clicked_and_a_zero_wait_is_one_look() {
    use v2_lib::autorun::popups::close_shown_within;
    let (mut d, seen) = banner_page(false, true);
    let r = recipe(with_popups(json!([cookie_banner()])));
    assert_eq!(close_shown_within(&mut d, &r, 0, &quick()).await, 0);
    assert_eq!(seen.looks_for("#cookieBanner.show"), 1);
    assert_eq!(close_shown_within(&mut d, &r, 150, &quick()).await, 0);
    assert!(seen.looks_for("#cookieBanner.show") > 2);
    assert!(seen.clicks().is_empty());
}

// ------------------------------------------------------------ message boxes

/// A page with message boxes, last on top: each is `(text, up)`, has its own
/// `.bootbox-accept`, and covers what is under it.
fn boxes_page(texts: &[&'static str]) -> (ScriptedDriver, Arc<Mutex<Vec<(&'static str, bool)>>>, Arc<Mutex<Vec<String>>>) {
    boxes_page_ignoring(texts, 0)
}

/// `boxes_page`, whose first `ignored` clicks on an OK button do nothing (a
/// message that is still fading in).
fn boxes_page_ignoring(
    texts: &[&'static str],
    mut ignored: u32,
) -> (ScriptedDriver, Arc<Mutex<Vec<(&'static str, bool)>>>, Arc<Mutex<Vec<String>>>) {
    let boxes = Arc::new(Mutex::new(texts.iter().map(|t| (*t, true)).collect::<Vec<_>>()));
    let clicks = Arc::new(Mutex::new(Vec::<String>::new()));
    let (b, c) = (boxes.clone(), clicks.clone());
    let mut probed = String::new();
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let object = params["objectId"].as_str().unwrap_or("").to_string();
        let boxes = b.lock().unwrap().clone();
        let index = |id: &str| id.split(':').nth(1).and_then(|n| n.parse::<usize>().ok());
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "DOM.describeNode" => json!({ "node": { "backendNodeId": index(&object).unwrap_or(0) as i64 + 1 } }),
            // The OK button of each box that is up, by role and name.
            "Accessibility.queryAXTree" => {
                let nodes: Vec<serde_json::Value> = (0..boxes.len())
                    .filter(|i| boxes[*i].1)
                    .map(|i| json!({ "role": { "value": "button" }, "name": { "value": "OK" }, "backendDOMNodeId": i + 1 }))
                    .collect();
                json!({ "nodes": nodes })
            }
            "DOM.resolveNode" => {
                json!({ "object": { "objectId": format!("ok:{}", params["backendNodeId"].as_i64().unwrap_or(1) - 1) } })
            }
            "Runtime.callFunctionOn" if f == v2_lib::autorun::popups::INSIDE_JS => {
                let mine = index(&object).filter(|_| !object.starts_with("aside"));
                let inside = params["arguments"].as_array().into_iter().flatten().any(|a| {
                    a["objectId"].as_str().and_then(index).is_some_and(|i| Some(i) == mine)
                });
                json!({ "result": { "value": inside } })
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => {
                probed = object.clone();
                let mut probe = common::ready_probe();
                let above = index(&object).map_or(0, |i| i + 1);
                if !object.starts_with("aside") && boxes.iter().skip(above).any(|x| x.1) {
                    probe["hit"] = json!(false);
                    probe["covered_by"] = json!("div.bootbox.modal");
                }
                json!({ "result": { "value": probe } })
            }
            "Runtime.callFunctionOn" if f == v2_lib::browser::locator::HAS_TEXT_JS => {
                let want = params["arguments"][0]["value"].as_str().unwrap_or("");
                json!({ "result": { "value": index(&object).is_some_and(|i| boxes[i].0.contains(want)) } })
            }
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() => {
                json!({ "result": { "objectId": format!("{}|{object}", params["arguments"][0]["value"].as_str().unwrap()) } })
            }
            "Runtime.getProperties" => {
                let (css, root) = object.split_once('|').unwrap_or(("", ""));
                let found: Vec<String> = match css {
                    ".bootbox.bootbox-alert" => (0..boxes.len()).filter(|i| boxes[*i].1).map(|i| format!("box:{i}")).collect(),
                    ".bootbox-accept" => match index(root) {
                        Some(i) => vec![format!("ok:{i}")],
                        None => (0..boxes.len()).filter(|i| boxes[*i].1).map(|i| format!("ok:{i}")).collect(),
                    },
                    "#save" => vec!["save".to_string()],
                    // Beside the message, under nothing.
                    "#aside" => vec!["aside:0".to_string()],
                    s if s.ends_with(".modal-footer button") => {
                        (0..boxes.len()).filter(|i| boxes[*i].1).map(|i| format!("ok:{i}")).collect()
                    }
                    _ => vec![],
                };
                let list: Vec<serde_json::Value> =
                    found.iter().enumerate().map(|(n, id)| json!({ "name": n.to_string(), "value": { "objectId": id } })).collect();
                json!({ "result": list })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                c.lock().unwrap().push(probed.clone());
                if let Some(i) = probed.strip_prefix("ok:").and_then(|n| n.parse::<usize>().ok()) {
                    if b.lock().unwrap()[i].0 == STAYS {
                    } else if ignored > 0 {
                        ignored -= 1;
                    } else {
                        b.lock().unwrap()[i].1 = false;
                    }
                }
                // A message that comes while the step is under way.
                if probed == "aside:0" {
                    for x in b.lock().unwrap().iter_mut().filter(|x| x.0 == LATER) {
                        x.1 = true;
                    }
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    boxes.lock().unwrap().iter_mut().filter(|x| x.0 == LATER).for_each(|x| x.1 = false);
    (d, boxes, clicks)
}

const LOAD_ERROR: &str = "Something went wrong while loading the page.";
const OTHER: &str = "Delete this record?";
/// A message no click closes, and one that comes after the first `#aside`.
const STAYS: &str = "Something went wrong while loading the page. It stays.";
const LATER: &str = "Something went wrong while loading the page. Again.";

fn project_with_the_built_ins_error_popup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let entry = serde_json::to_value(&builtin_recipe().close_when_shown[1]).unwrap();
    save_recipe(dir.path(), "Acme", "Web", &recipe(with_popups(json!([entry])))).unwrap();
    dir
}

/// `n` steps of one click on `#save` each: a step stops at its first failure.
async fn save_clicks(d: &mut ScriptedDriver, dir: &std::path::Path, n: usize) -> Vec<v2_lib::browser::actions::ActionOutcome> {
    let save = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let mut acc: Option<String> = None;
    let mut out = Vec::new();
    for _ in 0..n {
        out.extend(run_step(d, dir, "Acme", "Web", &step(vec![save.clone()]), &quick(), &mut acc).await.unwrap());
    }
    out
}

#[tokio::test]
async fn two_error_messages_are_closed_the_topmost_first() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, boxes, clicks) = boxes_page(&[LOAD_ERROR, LOAD_ERROR]);
    let out = save_clicks(&mut d, dir.path(), 1).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:1", "ok:0", "save"], "{out:?}");
    assert!(boxes.lock().unwrap().iter().all(|b| !b.1));
    assert!(out[0].ok, "{out:?}");
}

#[tokio::test]
async fn another_message_beside_the_error_one_is_left_alone() {
    let dir = project_with_the_built_ins_error_popup();
    // The other one underneath.
    let (mut d, boxes, clicks) = boxes_page(&[OTHER, LOAD_ERROR]);
    let out = save_clicks(&mut d, dir.path(), 1).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:1"], "{out:?}");
    assert_eq!(*boxes.lock().unwrap(), vec![(OTHER, true), (LOAD_ERROR, false)]);
    // Two errors with another under them: still only the errors.
    let (mut d, boxes, clicks) = boxes_page(&[OTHER, LOAD_ERROR, LOAD_ERROR]);
    save_clicks(&mut d, dir.path(), 2).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:2", "ok:1"]);
    assert_eq!(boxes.lock().unwrap()[0], (OTHER, true));
    // Alone, another message is not touched at all.
    let (mut d, _, clicks) = boxes_page(&[OTHER]);
    save_clicks(&mut d, dir.path(), 1).await;
    assert!(clicks.lock().unwrap().is_empty());
}

/// A landing that closed the consent banner does not then wait out its whole
/// look for an error message that, rightly, never comes.
#[tokio::test]
async fn an_error_popup_is_not_waited_for_at_a_landing() {
    let entry = serde_json::to_value(&builtin_recipe().close_when_shown[1]).unwrap();
    let r = recipe(with_popups(json!([cookie_banner(), entry])));
    let (mut d, _seen) = banner_page(true, true);
    let began = std::time::Instant::now();
    let closed = v2_lib::autorun::popups::close_shown_within(&mut d, &r, 5_000, &quick()).await;
    assert_eq!(closed, 1);
    assert!(began.elapsed() < std::time::Duration::from_secs(1), "{:?}", began.elapsed());
}

// ------------------------------------------- every error message, and counted

use v2_lib::autorun::closed_errors::collecting;

const ERR: &str = "page load error";

#[tokio::test]
async fn three_error_messages_are_all_closed_and_counted() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, boxes, clicks) = boxes_page(&[LOAD_ERROR, LOAD_ERROR, LOAD_ERROR]);
    let (out, closed) = collecting(save_clicks(&mut d, dir.path(), 1)).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:2", "ok:1", "ok:0", "save"], "{out:?}");
    assert!(boxes.lock().unwrap().iter().all(|b| !b.1));
    assert_eq!(out[0].detail, "clicked #save (closed the page load error 3 times first)");
    assert_eq!(closed.get(ERR), Some(&3));
}

#[tokio::test]
async fn the_sixth_error_message_is_left_and_said() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, boxes, clicks) = boxes_page(&[LOAD_ERROR; 6]);
    let (out, closed) = collecting(save_clicks(&mut d, dir.path(), 1)).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:5", "ok:4", "ok:3", "ok:2", "ok:1"], "{out:?}");
    assert_eq!(boxes.lock().unwrap().iter().filter(|b| b.1).count(), 1);
    assert!(out[0].detail.contains("still showing after it was closed 5 times"), "{}", out[0].detail);
    assert_eq!(closed.get(ERR), Some(&5));
}

/// A click while the message is still fading in is ignored: it is clicked
/// again until it goes, and counted once.
#[tokio::test]
async fn a_close_ignored_during_the_fade_is_clicked_again_and_counted_once() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page_ignoring(&[LOAD_ERROR], 1);
    let (out, closed) = collecting(save_clicks(&mut d, dir.path(), 1)).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:0", "ok:0", "save"], "{out:?}");
    assert_eq!(closed.get(ERR), Some(&1));
}

/// Another pop-up is tried once, whatever its close did, and is not counted.
#[tokio::test]
async fn another_pop_up_whose_close_is_ignored_is_tried_once_and_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut entry = serde_json::to_value(&builtin_recipe().close_when_shown[1]).unwrap();
    entry.as_object_mut().unwrap().remove("error");
    save_recipe(dir.path(), "Acme", "Web", &recipe(with_popups(json!([entry])))).unwrap();
    let (mut d, _boxes, clicks) = boxes_page_ignoring(&[LOAD_ERROR], u32::MAX);
    let (out, closed) = collecting(save_clicks(&mut d, dir.path(), 1)).await;
    assert_eq!(clicks.lock().unwrap().iter().filter(|c| *c == "ok:0").count(), 1, "{out:?}");
    assert!(closed.is_empty(), "{closed:?}");
}

#[test]
fn a_target_in_the_message_or_the_message_itself_is_left_to_the_action() {
    use v2_lib::autorun::popups::aimed_at;
    let p = builtin_recipe().close_when_shown[1].clone();
    let target = |v: serde_json::Value| -> v2_lib::browser::locator::Target { serde_json::from_value(v).unwrap() };
    let msg = serde_json::to_value(&p.shown).unwrap();
    let wider = json!({ "css": ".bootbox.bootbox-alert" });
    for inside in [
        msg.clone(),
        json!([msg.clone(), { "css": ".bootbox-body" }]),
        json!([wider.clone(), { "role": "button", "name": "OK" }]),
        wider.clone(),
        json!(".bootbox.bootbox-alert .modal-body"),
        serde_json::to_value(&p.close).unwrap(),
    ] {
        assert!(aimed_at(&[&target(inside.clone())], &p), "{inside}");
    }
    for outside in [json!({ "css": "#save" }), json!({ "css": ".bootbox.bootbox-confirm" }), json!({ "css": ".bootbox.bootbox-alerts" })] {
        assert!(!aimed_at(&[&target(outside.clone())], &p), "{outside}");
    }
}

#[tokio::test]
async fn an_action_inside_the_message_leaves_it() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page(&[LOAD_ERROR]);
    let p = builtin_recipe().close_when_shown[1].clone();
    let inside = json!([serde_json::to_value(&p.shown).unwrap(), { "css": ".bootbox-accept" }]);
    let click = action(json!({ "kind": "click", "selector": inside }));
    let mut acc: Option<String> = None;
    let (out, closed) = collecting(async {
        run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![click]), &quick(), &mut acc).await.unwrap()
    })
    .await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:0"], "{out:?}");
    assert!(!out[0].detail.contains("closed the"), "{}", out[0].detail);
    assert!(closed.is_empty());
}

// ---------------------------------------------------------- after a sign-in

async fn after_sign_in(d: &mut ScriptedDriver) -> v2_lib::autorun::closed_errors::ClosedErrors {
    let entry = builtin_recipe().close_when_shown[1].clone();
    let steps: Vec<v2_lib::autorun::recipe::RecipeStep> = serde_json::from_value(json!([
        { "kind": "when_visible", "selector": { "css": ".bootbox-accept" }, "within_ms": 60,
          "then": [ { "kind": "click", "selector": { "css": ".bootbox-accept" } } ] }
    ]))
    .unwrap();
    let policy = v2_lib::browser::actions::Policy::open();
    let popups = [entry];
    let (out, closed) =
        collecting(v2_lib::autorun::signin::run_after_sign_in(d, &steps, &popups, &quick(), &policy)).await;
    assert!(out.is_ok(), "{out:?}");
    closed
}

/// The sign-in's own step closes one message box of any text: one of the
/// listed error messages closed that way is still counted.
#[tokio::test]
async fn an_error_message_the_sign_ins_own_step_closed_is_counted() {
    let (mut d, _, clicks) = boxes_page(&[LOAD_ERROR]);
    assert_eq!(after_sign_in(&mut d).await.get(ERR), Some(&1));
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:0"]);
    // Another box it closed is nobody's error.
    let (mut d, _, _) = boxes_page(&[OTHER]);
    assert!(after_sign_in(&mut d).await.is_empty());
}

/// What that step leaves - it cannot tell several boxes apart - is closed
/// after it.
#[tokio::test]
async fn several_messages_after_a_sign_in_are_all_closed() {
    let (mut d, boxes, _) = boxes_page(&[LOAD_ERROR, LOAD_ERROR, LOAD_ERROR]);
    assert_eq!(after_sign_in(&mut d).await.get(ERR), Some(&3));
    assert!(boxes.lock().unwrap().iter().all(|b| !b.1));
}

// ------------------------------------------ inside, however it is written

async fn one_action(d: &mut ScriptedDriver, dir: &std::path::Path, a: serde_json::Value) -> Vec<v2_lib::browser::actions::ActionOutcome> {
    let mut acc: Option<String> = None;
    run_step(d, dir, "Acme", "Web", &step(vec![action(a)]), &quick(), &mut acc).await.unwrap()
}

#[tokio::test]
async fn a_target_inside_the_message_written_another_way_leaves_it() {
    for selector in [
        json!({ "role": "button", "name": "OK" }),
        json!({ "css": ".bootbox-accept" }),
        json!({ "css": ".bootbox.modal.show .modal-footer button" }),
    ] {
        let dir = project_with_the_built_ins_error_popup();
        let (mut d, _boxes, clicks) = boxes_page(&[LOAD_ERROR]);
        let click = json!({ "kind": "click", "selector": selector });
        let (out, closed) = collecting(one_action(&mut d, dir.path(), click)).await;
        assert_eq!(*clicks.lock().unwrap(), vec!["ok:0"], "{selector}: {out:?}");
        assert!(out[0].ok && !out[0].detail.contains("closed the"), "{selector}: {out:?}");
        assert!(closed.is_empty(), "{selector}");
    }
}

#[tokio::test]
async fn a_target_behind_the_message_has_it_closed_first() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page(&[LOAD_ERROR]);
    let (out, _) = collecting(one_action(&mut d, dir.path(), json!({ "kind": "click", "selector": { "css": "#save" } }))).await;
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:0", "save"], "{out:?}");
}

#[tokio::test]
async fn an_expect_no_change_on_the_message_leaves_it() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page(&[LOAD_ERROR]);
    let check = json!({ "kind": "expect_no_change", "selector": { "css": ".bootbox-accept" }, "within_ms": 200 });
    let (out, closed) = collecting(one_action(&mut d, dir.path(), check)).await;
    assert!(!out[0].detail.contains("closed the"), "{out:?}");
    assert!(closed.is_empty() && clicks.lock().unwrap().is_empty(), "{out:?}");
}

/// One close is given the close's own time in all, the last click included.
#[tokio::test]
async fn a_message_that_will_not_close_costs_one_close_in_all() {
    // Every click is ignored, and after 1.6 s the button cannot be clicked.
    let (mut d, _boxes, _clicks) = boxes_page_ignoring(&[LOAD_ERROR], u32::MAX);
    let began = std::time::Instant::now();
    d.covered_from = Some(began + std::time::Duration::from_millis(1_600));
    let timing = v2_lib::browser::timing::Timing { action_ms: 6_000, ..quick() };
    let entry = builtin_recipe().close_when_shown[1].clone();
    let policy = v2_lib::browser::actions::Policy::open();
    let targets = Vec::new();
    v2_lib::autorun::popups::close_listed(&mut d, &[entry], &targets, &timing, &policy, "here").await;
    assert!(began.elapsed() < std::time::Duration::from_millis(3_000), "{:?}", began.elapsed());
}

/// Having failed once in a step, it is not tried before every later action.
#[tokio::test]
async fn a_message_that_would_not_close_is_left_for_the_rest_of_the_step() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page_ignoring(&[LOAD_ERROR], u32::MAX);
    let aside = json!({ "kind": "click", "selector": { "css": "#aside" } });
    let mut acc: Option<String> = None;
    let two = step(vec![action(aside.clone()), action(aside)]);
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &two, &quick(), &mut acc).await.unwrap();
    let clicks = clicks.lock().unwrap().clone();
    let first_aside = clicks.iter().position(|c| c == "aside:0").expect("the first action ran");
    assert_eq!(clicks[first_aside..], ["aside:0", "aside:0"], "{out:?}");
    assert!(out[0].detail.contains("could not be closed"), "{out:?}");
}

/// A click that was not on the message is not waited on for it to go.
#[tokio::test]
async fn a_sign_ins_click_beside_the_message_is_not_waited_on_to_close_it() {
    let (mut d, _boxes, _) = boxes_page(&[LOAD_ERROR]);
    let steps: Vec<v2_lib::autorun::recipe::RecipeStep> =
        serde_json::from_value(json!([
            { "kind": "when_visible", "selector": { "css": "#aside" }, "within_ms": 100,
              "then": [ { "kind": "click", "selector": { "css": "#aside" } } ] }
        ]))
        .unwrap();
    let popups = [builtin_recipe().close_when_shown[1].clone()];
    let timing = v2_lib::browser::timing::Timing { action_ms: 6_000, ..quick() };
    let policy = v2_lib::browser::actions::Policy::open();
    let began = std::time::Instant::now();
    let (out, closed) =
        collecting(v2_lib::autorun::signin::run_after_sign_in(&mut d, &steps, &popups, &timing, &policy)).await;
    assert!(out.is_ok(), "{:?}", out.err());
    assert!(began.elapsed() < std::time::Duration::from_millis(1_500), "{:?}", began.elapsed());
    assert_eq!(closed.get(ERR), Some(&1), "it is closed after the steps");
}

/// The window's last full try counts the message its click closed.
#[tokio::test]
async fn a_message_closed_by_a_windows_last_try_is_counted() {
    let (mut d, _boxes, clicks) = boxes_page(&[LOAD_ERROR]);
    // The button is covered for as long as the window is watched.
    d.covered_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(5_200));
    let steps: Vec<v2_lib::autorun::recipe::RecipeStep> = serde_json::from_value(json!([
        { "kind": "when_visible", "selector": { "css": ".bootbox-accept" }, "within_ms": 4000,
          "then": [ { "kind": "click", "selector": { "css": ".bootbox-accept" } } ] }
    ]))
    .unwrap();
    let popups = [builtin_recipe().close_when_shown[1].clone()];
    let timing = v2_lib::browser::timing::Timing { action_ms: 8_000, ..quick() };
    let policy = v2_lib::browser::actions::Policy::open();
    let (out, closed) =
        collecting(v2_lib::autorun::signin::run_after_sign_in(&mut d, &steps, &popups, &timing, &policy)).await;
    assert!(out.is_ok(), "{:?}", out.err());
    assert_eq!(*clicks.lock().unwrap(), vec!["ok:0"]);
    assert_eq!(closed.get(ERR), Some(&1));
}

/// Left alone is that message, not every one of its name.
#[tokio::test]
async fn another_message_over_the_stuck_one_is_still_closed() {
    let dir = project_with_the_built_ins_error_popup();
    let (mut d, _boxes, clicks) = boxes_page(&[STAYS, LATER]);
    let aside = json!({ "kind": "click", "selector": { "css": "#aside" } });
    let mut acc: Option<String> = None;
    let two = step(vec![action(aside.clone()), action(aside)]);
    let (out, closed) = collecting(run_step(&mut d, dir.path(), "Acme", "Web", &two, &quick(), &mut acc)).await;
    let out = out.unwrap();
    let clicks = clicks.lock().unwrap().clone();
    let first_aside = clicks.iter().position(|c| c == "aside:0").expect("the first action ran");
    assert_eq!(clicks[first_aside..], ["aside:0", "ok:1", "aside:0"], "{out:?}");
    assert_eq!(closed.get(ERR), Some(&1));
}

/// `banner_page` whose x is only there once `x_after` has been clicked, and
/// whose banner, where `inside`, holds every element of the page.
fn odd_banner(x_after: Option<&'static str>, inside: bool) -> (ScriptedDriver, Seen) {
    let banner = Arc::new(AtomicBool::new(true));
    let clicks = Arc::new(Mutex::new(Vec::<String>::new()));
    let looks = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = Seen { clicks: clicks.clone(), looks: looks.clone(), banner: banner.clone() };
    let mut last = String::new();
    let d = ScriptedDriver::new(move |method, params| {
        let f = params["functionDeclaration"].as_str().unwrap_or("");
        let up = banner.load(Ordering::SeqCst);
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.callFunctionOn" if f == v2_lib::browser::input::PROBE_JS => json!({ "result": { "value": common::ready_probe() } }),
            "Runtime.callFunctionOn" if f == v2_lib::autorun::popups::INSIDE_JS => json!({ "result": { "value": inside } }),
            "Runtime.callFunctionOn"
                if f == v2_lib::browser::locator::VISIBLE_JS || f == v2_lib::browser::input::SHOWN_JS || f == v2_lib::browser::input::HAS_FOCUS_JS =>
            {
                json!({ "result": { "value": true } })
            }
            "Runtime.callFunctionOn" if params["arguments"][0]["value"].is_string() && params["objectId"] == "doc" => {
                last = params["arguments"][0]["value"].as_str().unwrap().to_string();
                looks.lock().unwrap().push(last.clone());
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => {
                let x = up && x_after.is_none_or(|a| clicks.lock().unwrap().iter().any(|c| c == a));
                let there = match last.as_str() {
                    "#cookieBanner.show" => up,
                    "#btnCookieClose" => x,
                    "#missing" | ".bootbox.bootbox-alert" => false,
                    _ => true,
                };
                json!({ "result": if there { vec![json!({ "name": "0", "value": { "objectId": "el" } })] } else { vec![] } })
            }
            "Runtime.callFunctionOn" => json!({ "result": { "value": "text" } }),
            "Runtime.evaluate" => json!({ "result": { "value": { "origin": "https://hr.example.internal", "entries": [] } } }),
            "Input.dispatchMouseEvent" if params["type"] == "mouseReleased" => {
                clicks.lock().unwrap().push(last.clone());
                if last == "#btnCookieClose" {
                    banner.store(false, Ordering::SeqCst);
                }
                json!({})
            }
            _ => json!({}),
        })
    });
    (d, seen)
}

/// Still sliding in at the first action: its close fails, and is tried again
/// before the next.
#[tokio::test]
async fn an_ordinary_pop_up_whose_close_failed_is_tried_again_before_the_next_action() {
    let dir = project_with_banner();
    let (mut d, seen) = odd_banner(Some("#save"), false);
    let mut acc: Option<String> = None;
    let a = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let b = action(json!({ "kind": "click", "selector": { "css": "#next" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![a, b]), &quick(), &mut acc).await.unwrap();
    assert!(out.iter().all(|o| o.ok), "{out:?}");
    assert_eq!(seen.clicks(), ["#save", "#btnCookieClose", "#next"]);
}

#[tokio::test]
async fn an_ordinary_pop_up_as_wide_as_the_page_is_still_closed() {
    let dir = project_with_banner();
    let (mut d, seen) = odd_banner(None, true);
    let mut acc: Option<String> = None;
    let a = action(json!({ "kind": "click", "selector": { "css": "#save" } }));
    let out = run_step(&mut d, dir.path(), "Acme", "Web", &step(vec![a]), &quick(), &mut acc).await.unwrap();
    assert!(out[0].ok, "{:?}", out[0]);
    assert_eq!(seen.clicks(), ["#btnCookieClose", "#save"]);
}
