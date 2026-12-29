//! Recording a sign-in recipe: what the page reports becomes steps and a
//! signed-in check, the review's field choices make the recipe, and the
//! recipe is saved only after it has signed in on its own.

use crate::common;

use common::{account, quick, stateful_app, ScriptedDriver, PASSWORD};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use v2_lib::autorun::recipe::{load_recipe, save_recipe, RecipeStep, SignInRecipe, PASSWORD as PASSWORD_SLOT, USERNAME};
use v2_lib::autorun::accounts::save_accounts;
use v2_lib::autorun::recorder::{locator_from_ax, AxLink, ClickHints, Ended, BROWSER_CLOSED, CANCELLED, HELD_JS};
use v2_lib::autorun::sessions::{now_ms, save_session};
use v2_lib::autorun::signin_recorder::{
    arm, capture, check_failure, check_marker_for, quiet_candidate, quiet_locator_from_ax, quiet_locator_from_hints,
    HAS_FIELD_INSIDE_JS, MARKER_NAMES_ACCOUNT, UNREADABLE_MARKER, css_escape, css_string, field_css, field_locator_from_ax, field_locator_from_hints,
    finish, menu_marker_from_hints, next_report, Captured, SignInClick, Draft, FieldChoice, FieldHints, FieldRole, Report, Seen, Step, BINDING,
    CHECK_BROWSER_SILENT, CHECK_START_DID_NOT_OPEN, LISTENER_JS, NO_MARKER, NO_STEPS, NO_SUBMIT, PICK_OFF_JS,
    PICK_ON_JS, UNREADABLE_CLICK, UNREADABLE_FIELD,
};
use v2_lib::browser::actions::Action;
use v2_lib::browser::cdp::Event;
use v2_lib::browser::locator::{LocatorStep, Target};
use v2_lib::browser::session::SavedSession;
use v2_lib::commands::autorun::close_autorun_browsers;
use v2_lib::commands::autorun_record::{auto_run_record_cancel, recording_is_going, RecorderClaim};
use v2_lib::commands::autorun_record_signin::{
    auto_run_record_sign_in_pick, auto_run_record_sign_in_stop, build_recipe, check_sign_in, current_draft,
    forget_draft, keep_draft, listen, open_the_recording, save_checked, save_checked_in, sign_in_recording_is_open, Listening, SignInFor,
    NO_DRAFT, OTHER_PROJECT,
};
use v2_lib::events::RecordingEvent;

fn exact_role(role: &str, name: &str) -> Target {
    Target::One(LocatorStep { role: Some(role.into()), name: Some(name.into()), exact: true, ..LocatorStep::default() })
}

fn css(s: &str) -> Target {
    Target::One(LocatorStep { css: Some(s.into()), ..LocatorStep::default() })
}

fn node(role: &str, name: &str) -> AxLink {
    AxLink { role: role.into(), name: name.into(), ignored: false }
}

fn hints(tag: &str, password: bool, id: &str, name: &str, placeholder: &str) -> FieldHints {
    FieldHints { tag: tag.into(), password, id: id.into(), name: name.into(), placeholder: placeholder.into() }
}

/// A page's report, the way the binding delivers it.
fn report(payload: Value) -> Event {
    Event { method: "Runtime.bindingCalled".into(), params: json!({ "name": BINDING, "payload": payload.to_string() }) }
}

fn field_report(i: u32, password: bool, id: &str) -> Event {
    report(json!({ "ev": "field", "doc": "d1", "i": i, "tag": "input", "password": password, "id": id, "name": "", "placeholder": "" }))
}

/// A click on or around a field: the page sends no words.
fn quiet_report(ev: &str, i: u32, role: &str, label: &str) -> Event {
    report(json!({ "ev": ev, "doc": "d1", "i": i, "quiet": true, "tag": "td", "role": role, "label": label, "text": "" }))
}

fn click_report(ev: &str, i: u32, text: &str) -> Event {
    report(json!({ "ev": ev, "doc": "d1", "i": i, "tag": "button", "role": "", "label": "", "text": text }))
}

/// The accessibility tree around held element `i` (backend 50 + i): one
/// node with this role and name, inside the page.
fn tree(i: usize, role: &str, name: &str) -> Value {
    json!({ "nodes": [
        { "nodeId": "1", "role": { "value": "RootWebArea" }, "name": { "value": "Sign in" }, "childIds": ["2"] },
        { "nodeId": "2", "role": { "value": role }, "name": { "value": name }, "parentId": "1", "backendDOMNodeId": 50 + i }
    ] })
}

/// A page holding these elements: `Some(tree)` still there, `None` gone.
/// Every `Runtime.evaluate` expression is kept in `evals`.
fn page_with(held: Vec<Option<Value>>, evals: Arc<std::sync::Mutex<Vec<String>>>) -> ScriptedDriver {
    page_hooked(held, evals, vec![], |_| {})
}

/// `page_with`, calling `on_eval` with each expression it is asked to run.
/// The held elements numbered in `inside` have a field inside them.
fn page_hooked(
    held: Vec<Option<Value>>,
    evals: Arc<std::sync::Mutex<Vec<String>>>,
    inside: Vec<usize>,
    mut on_eval: impl FnMut(&str) + Send + 'static,
) -> ScriptedDriver {
    let mut last_i = 0usize;
    ScriptedDriver::new(move |method, params| {
        Ok(match method {
            "Runtime.evaluate" if params["expression"] == "document" => json!({ "result": { "objectId": "doc" } }),
            "Runtime.evaluate" => {
                let expression = params["expression"].as_str().unwrap_or("");
                evals.lock().unwrap().push(expression.to_string());
                on_eval(expression);
                json!({ "result": { "value": null } })
            }
            "Runtime.callFunctionOn" if params["functionDeclaration"] == HELD_JS => {
                last_i = params["arguments"][1]["value"].as_u64().unwrap_or(0) as usize;
                json!({ "result": { "objectId": "arr" } })
            }
            "Runtime.getProperties" => match held.get(last_i) {
                Some(Some(_)) => json!({ "result": [{ "name": "0", "value": { "objectId": format!("el{last_i}") } }] }),
                _ => json!({ "result": [] }),
            },
            "DOM.describeNode" => {
                let i: i64 = params["objectId"].as_str().unwrap_or("el0")[2..].parse().unwrap_or(0);
                json!({ "node": { "backendNodeId": 50 + i } })
            }
            "DOM.resolveNode" => json!({ "object": { "objectId": format!("node{}", params["backendNodeId"]) } }),
            "Runtime.callFunctionOn" if params["functionDeclaration"] == HAS_FIELD_INSIDE_JS => {
                let backend: usize = params["objectId"].as_str().unwrap_or("node0")[4..].parse().unwrap_or(0);
                json!({ "result": { "value": inside.contains(&(backend - 50)) } })
            }
            "Accessibility.getPartialAXTree" => {
                let i = (params["backendNodeId"].as_i64().unwrap_or(50) - 50) as usize;
                held.get(i).cloned().flatten().unwrap_or(json!({ "nodes": [] }))
            }
            _ => json!({}),
        })
    })
}

fn no_evals() -> Arc<std::sync::Mutex<Vec<String>>> {
    Arc::new(std::sync::Mutex::new(vec![]))
}

// ---- the listener ----------------------------------------------------------

/// The listener sits on the page where the password is typed. It never
/// reads a field's value, reports only trusted events, and stops a click
/// only in pick mode.
#[test]
fn the_listener_never_reads_what_was_typed_and_stops_only_the_picked_click() {
    assert!(!LISTENER_JS.contains(".value"), "the listener must never read a value");
    assert!(!LISTENER_JS.contains("'value'") && !LISTENER_JS.contains("\"value\""), "nor a value attribute");
    assert!(LISTENER_JS.contains(BINDING));
    assert!(
        LISTENER_JS.contains("near.querySelector('input,textarea,select,[contenteditable]')"),
        "a click on or around a field sends no words"
    );
    for ev in ["'input'", "'change'", "'focusout'", "'keydown'", "'click'"] {
        assert!(LISTENER_JS.contains(&format!("addEventListener({ev}")), "listens for {ev}");
    }
    assert_eq!(LISTENER_JS.matches("isTrusted").count(), 5, "every handler ignores events a script made");
    // One place stops an event, and it is reached only in pick mode: the
    // picked click, and its press and release.
    assert_eq!(LISTENER_JS.matches("preventDefault").count(), 1);
    assert_eq!(LISTENER_JS.matches("stopImmediatePropagation").count(), 1);
    assert_eq!(LISTENER_JS.matches("hush(e)").count(), 2);
    assert!(LISTENER_JS.contains("if (!(press === null ? letThrough(e) : press)) hush(e);"), "release follows the press");
    assert!(LISTENER_JS.contains("press = letThrough(e);"), "the press decides");
    assert!(LISTENER_JS.contains("const decided = e.detail > 0 ? press : null;
    press = null;"), "the click ends it; a keyboard click ignores it");
    assert!(LISTENER_JS.contains("['contextmenu', 'dragstart']") && LISTENER_JS.contains("{ press = null; }"), "a press that never clicks is forgotten");
    assert!(LISTENER_JS.contains("if (decided === null ? letThrough(e) : decided) { opened = true; return; }"), "a menu or Shift click is let through");
    assert!(LISTENER_JS.contains("e.shiftKey ||"));
    assert!(LISTENER_JS.contains("up <= 3"), "the opener is looked for up to 3 levels up");
    for attr in [
        "[aria-haspopup]:not([aria-haspopup=\"false\"])",
        "[aria-expanded=\"false\"]",
        "[data-toggle=\"dropdown\"]",
        "[data-bs-toggle=\"dropdown\"]",
    ] {
        assert!(LISTENER_JS.contains(attr), "{attr} opens a menu");
    }
    assert!(LISTENER_JS.contains("if (n.matches(IN_MENU)) return false;"), "an item inside an open menu is not its opener");
    assert!(
        LISTENER_JS.contains("const inMenu = opened || inOpenMenu(el);
      clicked('marker', el, inMenu);"),
        "a pick again inside the open menu is in the menu"
    );
    assert!(
        LISTENER_JS.contains(r#"const BOX = 'ul,ol,[role="menubar"],[role="group"],[role="listbox"],[role="menu"],.dropdown-menu';"#),
        "the climb stops at a list or menu container"
    );
    assert!(
        LISTENER_JS.contains("if (n.matches(BOX)) return false;
        if (opener) return true;"),
        "an opener above a container is not reached from inside it"
    );
    assert!(LISTENER_JS.contains("if (picked && letThrough(e, true)) return;"), "after the pick, menu clicks are still not recorded");
    assert!(LISTENER_JS.contains("menu: !!menu,"));
    let pick = LISTENER_JS.find("window.__tcmRecPick = false;
      hush(e);").expect("pick mode");
    assert_eq!(LISTENER_JS.matches("window.__tcmRecPick = false;
      hush(e);").count(), 1);
    let stop = LISTENER_JS[pick..].find("hush(e)").unwrap();
    assert!(stop < 80, "only the picked click is stopped");
    for ev in ["pointerdown", "mousedown", "pointerup", "mouseup"] {
        assert!(LISTENER_JS.contains(&format!("'{ev}'")), "pick mode stops {ev}");
    }
    assert!(LISTENER_JS.contains("button[type=submit],input[type=submit],button:not([type])"), "Enter's button");
    // Enter's click is decided once the page has had the event.
    assert!(LISTENER_JS.contains("if (e.defaultPrevented) {
        enterButton = null;"), "{LISTENER_JS}");
    assert!(LISTENER_JS.contains("window.addEventListener('keydown', afterPage)"));
    assert!(LISTENER_JS.contains("setTimeout(decide, 0)"));
    assert!(LISTENER_JS.contains("quiet: quiet,"), "a quiet click says so");
    assert_eq!(PICK_ON_JS, "window.__tcmRecPick = true");
    assert_eq!(PICK_OFF_JS, "window.__tcmRecPick = false");
}

#[tokio::test]
async fn arming_adds_the_binding_and_the_listener_to_every_new_document() {
    let mut d = ScriptedDriver::new(|_, _| Ok(json!({})));
    arm(&mut d).await.unwrap();
    assert_eq!(d.methods(), vec!["Runtime.enable", "Runtime.addBinding", "Page.addScriptToEvaluateOnNewDocument"]);
    assert_eq!(d.calls_to("Runtime.addBinding")[0]["name"], BINDING);
    assert_eq!(d.calls_to("Page.addScriptToEvaluateOnNewDocument")[0]["source"], LISTENER_JS);
}

#[tokio::test]
async fn each_kind_of_report_is_read_back_and_another_binding_is_ignored() {
    let mut d = ScriptedDriver::new(|_, _| Ok(json!({})));
    d.events.push_back(Event { method: "Runtime.bindingCalled".into(), params: json!({ "name": "__tcmRecordClick", "payload": "{}" }) });
    d.events.push_back(field_report(0, true, "pw"));
    d.events.push_back(click_report("click", 1, "Next"));
    d.events.push_back(click_report("marker", 2, "Sign out"));
    d.events.push_back(report(json!({ "ev": "no_submit", "doc": "d1" })));
    let wait = Duration::from_millis(10);
    assert_eq!(next_report(&mut d, wait).await.unwrap(), None);
    match next_report(&mut d, wait).await.unwrap() {
        Some(Report::Field(f)) => {
            assert_eq!((f.doc.as_str(), f.i), ("d1", 0));
            assert_eq!(f.hints, hints("input", true, "pw", "", ""));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(next_report(&mut d, wait).await.unwrap(), Some(Report::Click(c)) if c.click.i == 1 && c.click.hints.text == "Next" && !c.quiet));
    assert!(matches!(next_report(&mut d, wait).await.unwrap(), Some(Report::Marker(c)) if c.click.i == 2));
    assert_eq!(next_report(&mut d, wait).await.unwrap(), Some(Report::NoSubmit {}));
    assert_eq!(next_report(&mut d, wait).await.unwrap(), None, "nothing more: a timeout is not an error");
}

// ---- locating a field ------------------------------------------------------

#[test]
fn a_field_is_named_by_its_own_accessible_role_and_name() {
    assert_eq!(field_locator_from_ax(&[node("textbox", "  Email \n address "), node("form", "")]), Some(exact_role("textbox", "Email address")));
    assert_eq!(field_locator_from_ax(&[node("searchbox", "Find")]), Some(exact_role("searchbox", "Find")));
    let ignored = [AxLink { role: "generic".into(), name: String::new(), ignored: true }, node("textbox", "Password")];
    assert_eq!(field_locator_from_ax(&ignored), Some(exact_role("textbox", "Password")));
    assert_eq!(field_locator_from_ax(&[node("textbox", "  ")]), None, "a field with no name");
    assert_eq!(field_locator_from_ax(&[node("generic", "Email"), node("textbox", "Email")]), None, "only the field's own node");
    assert_eq!(field_locator_from_ax(&[]), None);
}

#[test]
fn a_fields_css_is_its_id_else_its_name_else_the_password_field_else_its_placeholder() {
    assert_eq!(field_css(&hints("input", true, "pw", "password", "Password")), Some("#pw".into()));
    assert_eq!(field_css(&hints("INPUT", true, "", "password", "Password")), Some("input[name=\"password\"]".into()));
    assert_eq!(field_css(&hints("input", true, " ", "", "Password")), Some("input[type=\"password\"]".into()));
    assert_eq!(field_css(&hints("textarea", false, "", "", "Say why")), Some("textarea[placeholder=\"Say why\"]".into()));
    assert_eq!(field_css(&hints("", false, "", "", "Email")), Some("input[placeholder=\"Email\"]".into()));
    assert_eq!(field_css(&hints("input", false, "", "", "")), None);
    assert_eq!(field_locator_from_hints(&hints("input", false, "user", "", "")), Some(css("#user")));
    assert_eq!(field_locator_from_hints(&hints("input", false, "", "", "")), None);
}

#[test]
fn ids_and_attribute_values_are_escaped_the_way_css_reads_them() {
    assert_eq!(css_escape("user"), "user");
    assert_eq!(css_escape("1st"), "\\31 st");
    assert_eq!(css_escape("-1"), "-\\31 ");
    assert_eq!(css_escape("-"), "\\-");
    assert_eq!(css_escape("a.b:c[0]"), "a\\.b\\:c\\[0\\]");
    assert_eq!(css_escape("a b"), "a\\ b");
    assert_eq!(css_escape("é_x-2"), "é_x-2");
    assert_eq!(css_escape("a\u{1}b"), "a\\1 b");
    assert_eq!(css_escape("a\0"), "a\u{FFFD}");
    assert_eq!(css_string("say \"hi\" \\ now"), "\"say \\\"hi\\\" \\\\ now\"");
    assert_eq!(css_string("a\nb"), "\"a\\a b\"");
    assert_eq!(field_css(&hints("input", false, "login:user", "", "")), Some("#login\\:user".into()));
    assert_eq!(field_css(&hints("input", false, "", "a\"b", "")), Some("input[name=\"a\\\"b\"]".into()));
}

// ---- the recording ---------------------------------------------------------

#[tokio::test]
async fn a_recording_keeps_fields_and_clicks_in_order_and_the_picked_check() {
    let evals = no_evals();
    // 0: the username field (named by the tree); 1: the password field,
    // gone by the time it is asked about (named by its id); 2: the Next
    // button, gone (named by its words); 3: the signed-in check.
    let mut d = page_with(
        vec![Some(tree(0, "textbox", "Email")), None, None, Some(tree(3, "button", "Sign out"))],
        evals.clone(),
    );
    d.events.push_back(field_report(0, false, "email"));
    d.events.push_back(field_report(0, false, "email"));
    d.events.push_back(field_report(1, true, "pw"));
    d.events.push_back(click_report("click", 2, "Next"));
    d.events.push_back(report(json!({ "ev": "no_submit", "doc": "d1" })));
    d.events.push_back(click_report("marker", 3, "Sign out"));
    let (stop, cancel, pick) = (AtomicBool::new(true), AtomicBool::new(false), AtomicBool::new(true));
    let mut seen: Vec<String> = vec![];
    let captured = capture(&mut d, &stop, &cancel, &pick, &mut |s| {
        seen.push(match s {
            Seen::Step(n, Step::Click(t)) => format!("{n} click {}", t.describe()),
            Seen::Step(n, Step::Field { target, password }) => format!("{n} field {} {password}", target.describe()),
            Seen::Marker(t, _) => format!("marker {}", t.describe()),
            Seen::Unreadable(why) => why.to_string(),
        })
    })
    .await;
    assert_eq!(
        captured.steps,
        vec![
            Step::Field { target: exact_role("textbox", "Email"), password: false },
            Step::Field { target: css("#pw"), password: true },
            Step::Click(Target::One(LocatorStep { text: Some("Next".into()), exact: true, ..LocatorStep::default() })),
        ],
        "a field reported twice in a row is one step"
    );
    assert_eq!(captured.marker, Some(exact_role("button", "Sign out")));
    assert_eq!(captured.ended, Ended::Stopped { href: String::new() });
    assert_eq!(
        seen,
        vec![
            "1 field textbox \"Email\" false".to_string(),
            "2 field #pw true".into(),
            "3 click text \"Next\"".into(),
            NO_SUBMIT.into(),
            "marker button \"Sign out\"".into(),
        ]
    );
    assert!(!pick.load(Ordering::SeqCst), "a marker ends pick mode");
    assert!(evals.lock().unwrap().contains(&PICK_OFF_JS.to_string()), "and turns it off on the page");
    let (steps, marker, _) = finish(captured).unwrap();
    assert_eq!((steps.len(), marker.is_some()), (3, true));
}

fn menu_report(i: u32, text: &str) -> Event {
    report(json!({ "ev": "marker", "doc": "d1", "i": i, "menu": true, "tag": "a", "role": "", "label": "", "text": text }))
}

#[test]
fn a_check_picked_inside_a_menu_is_found_by_its_words() {
    let c: SignInClick = serde_json::from_value(json!({ "doc": "d1", "i": 0, "menu": true, "tag": "a", "role": "menuitem", "label": "", "text": " Sign 
 out " })).unwrap();
    assert!(c.menu);
    assert_eq!(menu_marker_from_hints(&c), Some(Target::One(LocatorStep { text: Some("Sign out".into()), exact: true, ..LocatorStep::default() })));
    let quiet = SignInClick { quiet: true, ..c.clone() };
    assert_eq!(menu_marker_from_hints(&quiet), None);
    let long = serde_json::from_value::<SignInClick>(json!({ "doc": "d1", "i": 0, "menu": true, "text": "x".repeat(81) })).unwrap();
    assert_eq!(menu_marker_from_hints(&long), None);
    let old: SignInClick = serde_json::from_value(json!({ "doc": "d1", "i": 0, "text": "Sign out" })).unwrap();
    assert!(!old.menu, "a report without the flag is a plain pick");
}

#[tokio::test]
async fn a_check_inside_a_menu_reaches_the_draft_the_view_the_event_and_the_recipe() {
    // held element 0 is in the tree as button "Sign out": the in-menu pick
    // must still be named by its words, not by the tree.
    let mut d = page_with(vec![Some(tree(0, "button", "Sign out"))], no_evals());
    d.events.push_back(field_report(1, false, "user")); // a step, so finish succeeds
    d.events.push_back(menu_report(0, "Sign out"));
    let mut heard: Vec<RecordingEvent> = vec![];
    let captured = listen(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |e| heard.push(e)).await;
    let words = Target::One(LocatorStep { text: Some("Sign out".into()), exact: true, ..LocatorStep::default() });
    assert_eq!(captured.marker, Some(words.clone()));
    assert!(captured.marker_in_menu);
    let marker_event = heard.iter().find(|e| e.kind == "marker").unwrap();
    assert!(marker_event.in_menu && marker_event.readable == "text \"Sign out\"");
    assert_eq!(serde_json::to_value(&heard[0]).unwrap().get("in_menu"), None, "only a marker carries it");
    let (steps, marker, in_menu) = finish(captured).unwrap();
    let draft = Draft { organization: "acme".into(), project: "Web".into(), start_url: "https://hr.example.internal/".into(), steps, marker, marker_in_menu: in_menu };
    assert!(draft.view().marker_in_menu);
    let recipe = draft.recipe(&[choice(FieldRole::Username, "")], None).unwrap();
    assert!(recipe.signed_in_in_menu);
    assert_eq!(recipe.signed_in, words);
}

#[tokio::test]
async fn the_last_pick_decides_whether_the_check_is_inside_a_menu() {
    let mut d = page_with(vec![None, None], no_evals());
    d.events.push_back(menu_report(0, "Sign out"));
    d.events.push_back(click_report("marker", 1, "Home"));
    let captured = capture(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |_| {}).await;
    assert_eq!(captured.marker.as_ref().map(Target::describe), Some("text \"Home\"".to_string()));
    assert!(!captured.marker_in_menu);
}

#[tokio::test]
async fn a_wordless_check_inside_a_menu_falls_back_to_the_tree_and_keeps_the_flag() {
    let mut d = page_with(vec![Some(tree(0, "menuitem", "Sign out"))], no_evals());
    d.events.push_back(menu_report(0, ""));
    let captured = capture(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |_| {}).await;
    assert_eq!(captured.marker, Some(exact_role("menuitem", "Sign out")));
    assert!(captured.marker_in_menu);
}

#[test]
fn a_check_inside_a_menu_that_names_the_account_is_still_refused() {
    let c: SignInClick = serde_json::from_value(json!({ "doc": "d1", "i": 0, "menu": true, "text": "kim" })).unwrap();
    let marker = menu_marker_from_hints(&c).unwrap();
    assert_eq!(check_marker_for(&marker, &account()).unwrap_err(), MARKER_NAMES_ACCOUNT);
}

#[tokio::test]
async fn pick_mode_is_put_back_on_the_page_until_a_marker_arrives() {
    let evals = no_evals();
    let stop = Arc::new(AtomicBool::new(false));
    // Stop is pressed once pick mode has been put back on the page once.
    let stop_after = stop.clone();
    let mut d = page_hooked(vec![], evals.clone(), vec![], move |expression| {
        if expression == PICK_ON_JS {
            stop_after.store(true, Ordering::SeqCst);
        }
    });
    d.events.push_back(click_report("click", 0, "Next"));
    let pick = AtomicBool::new(true);
    let captured = capture(&mut d, &stop, &AtomicBool::new(false), &pick, &mut |_| {}).await;
    assert_eq!(captured.steps.len(), 1);
    assert_eq!(captured.marker, None);
    assert!(pick.load(Ordering::SeqCst), "still waiting for the pick");
    assert_eq!(evals.lock().unwrap().iter().filter(|e| *e == PICK_ON_JS).count(), 1);

    // Without pick mode nothing is put on the page.
    let evals = no_evals();
    let mut d = page_with(vec![], evals.clone());
    let captured = capture(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(false), &mut |_| {}).await;
    assert!(captured.steps.is_empty());
    assert!(evals.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_click_or_field_that_cannot_be_named_is_a_note_not_a_step() {
    let mut d = page_with(vec![None, None], no_evals());
    d.events.push_back(click_report("click", 0, ""));
    d.events.push_back(field_report(1, false, ""));
    let mut notes: Vec<String> = vec![];
    let captured = capture(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(false), &mut |s| {
        if let Seen::Unreadable(why) = s {
            notes.push(why.to_string());
        }
    })
    .await;
    assert!(captured.steps.is_empty());
    assert_eq!(notes, vec![UNREADABLE_CLICK.to_string(), UNREADABLE_FIELD.to_string()]);
    assert_eq!(finish(captured).unwrap_err(), NO_STEPS);
}

#[tokio::test]
async fn a_closed_browser_or_a_cancel_ends_the_recording_with_nothing() {
    let mut d = page_with(vec![Some(tree(0, "textbox", "Email"))], no_evals());
    d.closed_when_drained = true;
    d.events.push_back(field_report(0, false, "email"));
    let mut heard: Vec<RecordingEvent> = vec![];
    let captured = listen(&mut d, &AtomicBool::new(false), &AtomicBool::new(false), &AtomicBool::new(false), &mut |e| heard.push(e)).await;
    assert_eq!(captured.ended, Ended::Closed);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert_eq!((heard[0].kind.as_str(), heard[0].index, heard[0].readable.as_str()), ("field", 1, "textbox \"Email\""));
    assert_eq!((heard[1].kind.as_str(), heard[1].detail.as_str()), ("closed", BROWSER_CLOSED));
    assert_eq!(finish(captured).unwrap_err(), BROWSER_CLOSED);

    let mut d = page_with(vec![], no_evals());
    d.events.push_back(click_report("click", 0, "Next"));
    let captured = capture(&mut d, &AtomicBool::new(false), &AtomicBool::new(true), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(captured, Captured { steps: vec![], marker: None, marker_in_menu: false, ended: Ended::Cancelled });
    assert_eq!(finish(captured).unwrap_err(), CANCELLED);
}

#[tokio::test]
async fn every_event_carries_locator_words_and_says_which_field_is_the_password() {
    let mut d = page_with(vec![None, Some(tree(1, "textbox", "Password")), None, Some(tree(3, "link", "Kim"))], no_evals());
    d.events.push_back(field_report(0, false, "user"));
    d.events.push_back(field_report(1, true, "pw"));
    d.events.push_back(click_report("click", 2, "Sign in"));
    d.events.push_back(click_report("marker", 3, "Kim"));
    let mut heard: Vec<RecordingEvent> = vec![];
    listen(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |e| heard.push(e)).await;
    let rows: Vec<(String, u32, String, bool)> =
        heard.iter().map(|e| (e.kind.clone(), e.index, e.readable.clone(), e.password)).collect();
    assert_eq!(
        rows,
        vec![
            ("field".to_string(), 1, "#user".to_string(), false),
            ("field".into(), 2, "textbox \"Password\"".into(), true),
            ("click".into(), 3, "text \"Sign in\"".into(), false),
            ("marker".into(), 0, "link \"Kim\"".into(), false),
        ]
    );
    for e in &heard {
        assert!(!format!("{e:?}").contains(PASSWORD), "{e:?}");
    }
}

// ---- from a draft to a recipe ----------------------------------------------

fn draft() -> Draft {
    Draft {
        organization: "acme".into(),
        project: "Web".into(),
        start_url: "https://hr.example.internal/".into(),
        steps: vec![
            Step::Field { target: css("#user"), password: false },
            Step::Click(exact_role("button", "Next")),
            Step::Field { target: css("#pass"), password: true },
            Step::Field { target: css("#domain"), password: false },
            Step::Click(css("#go")),
        ],
        marker: Some(css("#marker")),
        marker_in_menu: false,
    }
}

fn choice(role: FieldRole, text: &str) -> FieldChoice {
    FieldChoice { role, text: text.into() }
}

fn roles() -> Vec<FieldChoice> {
    vec![choice(FieldRole::Username, ""), choice(FieldRole::Password, ""), choice(FieldRole::Text, "CORP")]
}

fn fill(target: Target, value: &str) -> RecipeStep {
    RecipeStep::Do(Action::Fill { selector: target, value: value.into(), sensitive: false })
}

fn click(target: Target) -> RecipeStep {
    RecipeStep::Do(Action::Click { selector: target })
}

#[test]
fn a_draft_becomes_a_recipe_with_placeholders_fixed_text_and_the_default_settings() {
    let recipe = draft().recipe(&roles(), None).unwrap();
    assert!(!draft().view().marker_in_menu);
    assert!(!Draft { marker: None, marker_in_menu: true, ..draft() }.view().marker_in_menu);
    assert_eq!(
        recipe,
        SignInRecipe {
            start_url: "https://hr.example.internal/".into(),
            steps: vec![
                fill(css("#user"), USERNAME),
                click(exact_role("button", "Next")),
                fill(css("#pass"), PASSWORD_SLOT),
                fill(css("#domain"), "CORP"),
                click(css("#go")),
            ],
            after_sign_in: vec![],
            menu_preferences: None,
            modes: vec![],
            password_reset: None,
            close_when_shown: vec![],
            wait_while_shown: vec![],
            home_ready: None,
            signed_in: css("#marker"),
            signed_in_in_menu: false,
            allowed_origins: vec![],
            session_minutes: 480,
        }
    );
}

#[test]
fn a_draft_keeps_the_projects_after_sign_in_sites_and_session_length() {
    let existing: SignInRecipe = serde_json::from_value(json!({
        "start_url": "https://old.example.internal/",
        "steps": [ { "kind": "click", "selector": { "css": "#old" } } ],
        "after_sign_in": [ { "kind": "click", "selector": { "css": "#menu" } } ],
        "signed_in": { "css": "#old-marker" },
        "allowed_origins": ["https://sso.example.internal"],
        "session_minutes": 90
    }))
    .unwrap();
    let recipe = draft().recipe(&roles(), Some(&existing)).unwrap();
    assert_eq!(recipe.start_url, "https://hr.example.internal/", "the recording's own start address");
    assert_eq!(recipe.signed_in, css("#marker"), "and its own check");
    assert_eq!(recipe.steps.len(), 5);
    assert_eq!(recipe.after_sign_in, existing.after_sign_in);
    assert_eq!(recipe.allowed_origins, existing.allowed_origins);
    assert_eq!(recipe.session_minutes, 90);
}

#[test]
fn a_draft_is_refused_without_a_check_steps_or_usable_fixed_text() {
    let mut no_marker = draft();
    no_marker.marker = None;
    assert_eq!(no_marker.recipe(&roles(), None).unwrap_err(), NO_MARKER);

    let mut no_steps = draft();
    no_steps.steps.clear();
    assert_eq!(no_steps.recipe(&[], None).unwrap_err(), NO_STEPS);

    let blank = vec![choice(FieldRole::Username, ""), choice(FieldRole::Password, ""), choice(FieldRole::Text, "  ")];
    assert_eq!(draft().recipe(&blank, None).unwrap_err(), "step 4: type the fixed text, or choose Username or Password");

    for slot in [USERNAME, PASSWORD_SLOT] {
        let placeholder =
            vec![choice(FieldRole::Username, ""), choice(FieldRole::Password, ""), choice(FieldRole::Text, &format!("x{slot}"))];
        let err = draft().recipe(&placeholder, None).unwrap_err();
        assert!(err.starts_with("step 4: fixed text cannot hold {{username}} or {{password}}"), "{err}");
    }

    let err = draft().recipe(&roles()[..2], None).unwrap_err();
    assert_eq!(err, "the field choices do not match the recording - record it again");

    let mut bad_start = draft();
    bad_start.start_url = "hr.example.internal".into();
    assert_eq!(bad_start.recipe(&roles(), None).unwrap_err(), "the start address must be a full http or https address");
}

#[test]
fn the_draft_the_dialog_sees_is_words_only() {
    let view = draft().view();
    let kinds: Vec<(&str, &str, bool)> =
        view.steps.iter().map(|s| (s.kind.as_str(), s.readable.as_str(), s.password)).collect();
    assert_eq!(
        kinds,
        vec![
            ("field", "#user", false),
            ("click", "button \"Next\"", false),
            ("field", "#pass", true),
            ("field", "#domain", false),
            ("click", "#go", false),
        ]
    );
    assert_eq!(view.marker, "#marker");
    let mut none = draft();
    none.marker = None;
    assert_eq!(none.view().marker, "");
}

#[test]
fn a_check_that_fails_says_which_part_and_never_the_address() {
    assert_eq!(check_failure("anything", true), CHECK_BROWSER_SILENT);
    assert_eq!(check_failure("the sign-in page did not open: net::ERR at https://hr.example.internal/", false), CHECK_START_DID_NOT_OPEN);
    let after = check_failure("signed in as Kim, but after_sign_in step 2 stopped: no element matched #menu", false);
    assert_eq!(
        after,
        "the recorded sign-in worked, but the recipe's after-sign-in steps did not - nothing was saved. After-sign-in step 2 stopped: no element matched #menu"
    );
    let marker = check_failure(
        "the recipe ran, but link \"Kim\" never appeared - check the username and password for \"admin\", and the recipe's signed_in locator",
        false,
    );
    assert!(marker.starts_with("the recorded steps ran, but the signed-in check never appeared"), "{marker}");
    assert!(marker.ends_with("(link \"Kim\")"), "{marker}");
    assert_eq!(
        check_failure("sign-in stopped at step 2: no element matched #pass", false),
        "the check did not sign in - nothing was saved: sign-in stopped at step 2: no element matched #pass"
    );
}

// ---- the check -------------------------------------------------------------

/// The recipe `stateful_app` answers to, as a recording of it makes it.
fn recorded_recipe() -> SignInRecipe {
    let d = Draft {
        organization: "acme".into(),
        project: "Web".into(),
        start_url: "https://hr.example.internal/".into(),
        steps: vec![
            Step::Field { target: css("#user"), password: false },
            Step::Field { target: css("#pass"), password: true },
            Step::Click(css("#go")),
        ],
        marker: Some(css("#marker")),
        marker_in_menu: false,
    };
    d.recipe(&[choice(FieldRole::Username, ""), choice(FieldRole::Password, "")], None).unwrap()
}

#[tokio::test]
async fn the_check_signs_in_through_the_recorded_steps_never_a_saved_session() {
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let saved = SavedSession {
        saved_at_ms: now_ms(),
        cookies: vec![json!({ "name": "sid", "value": "abc", "domain": "hr.example.internal", "path": "/", "session": true })],
        local_storage: vec![],
    };
    save_session(dir.path(), "admin", &saved).unwrap();
    // A saved session this app would accept: the check must not use it.
    let (mut d, state) = stateful_app(true, None);
    check_sign_in(&mut d, dir.path(), &recorded_recipe(), &account(), &quick(), &mut v2_lib::autorun::lease::Held::setup()).await.unwrap();
    assert!(!state.restored.load(Ordering::SeqCst), "no saved session was put back");
    assert!(state.typed_password.load(Ordering::SeqCst), "the password was typed");
    assert!(d.calls_to("Network.setCookies").is_empty());
}

#[tokio::test]
async fn a_check_whose_step_finds_nothing_says_which_step_and_never_the_password() {
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    let (mut d, _state) = stateful_app(false, Some("#pass"));
    let err = check_sign_in(&mut d, dir.path(), &recorded_recipe(), &account(), &quick(), &mut v2_lib::autorun::lease::Held::setup()).await.unwrap_err();
    assert!(err.starts_with("the check did not sign in - nothing was saved: sign-in stopped at step 2"), "{err}");
    assert!(!err.contains(PASSWORD) && !err.contains("://"), "{err}");
}

/// A check kept inside a menu that is already in the sign-in page's own
/// document would read a wrong password as signed in: refused, with the
/// sentence, before any step runs. One that is not there is accepted.
#[tokio::test]
async fn a_check_inside_a_menu_that_is_already_on_the_sign_in_page_is_refused() {
    let _held = crate::serial::held_browsers();
    let _leases = crate::serial::account_leases();
    let in_menu = SignInRecipe { signed_in_in_menu: true, ..recorded_recipe() };

    // The page holds the (hidden) check before anybody has signed in.
    let dir = tempfile::tempdir().unwrap();
    let (mut d, state) = common::stateful_app_marker_hidden();
    state.signed_in.store(true, Ordering::SeqCst);
    let err = check_sign_in(&mut d, dir.path(), &in_menu, &account(), &quick(), &mut v2_lib::autorun::lease::Held::setup())
        .await
        .unwrap_err();
    assert_eq!(err, v2_lib::autorun::signin_recorder::CHECK_ON_SIGN_IN_PAGE);
    assert!(!err.contains("://") && !err.contains("/#"), "{err}");
    assert!(!state.typed_password.load(Ordering::SeqCst), "no step ran");
    assert!(d.calls_to("Input.insertText").is_empty(), "nothing was typed");

    // It appears only once signed in: accepted.
    let dir = tempfile::tempdir().unwrap();
    let (mut d, _state) = common::stateful_app_marker_hidden();
    check_sign_in(&mut d, dir.path(), &in_menu, &account(), &quick(), &mut v2_lib::autorun::lease::Held::setup())
        .await
        .unwrap();

    // A visible check is not looked for there: the same page is not refused.
    let dir = tempfile::tempdir().unwrap();
    let (mut d, state) = stateful_app(false, None);
    state.signed_in.store(true, Ordering::SeqCst);
    check_sign_in(&mut d, dir.path(), &recorded_recipe(), &account(), &quick(), &mut v2_lib::autorun::lease::Held::setup())
        .await
        .unwrap();
}

// ---- the kept draft, and the recorder's one slot ---------------------------

/// Everything that touches the process-wide draft or the recorder's slot,
/// in one test under the suite's autorun lock.
#[tokio::test]
async fn the_draft_is_kept_per_project_and_a_sign_in_recording_shares_the_recorders_cancel() {
    let _claims = crate::serial::autorun();
    // Reaches `held::close_all`, which closes every held template browser.
    let _held = crate::serial::held_browsers();
    let dir = tempfile::tempdir().unwrap();

    forget_draft();
    assert_eq!(build_recipe(dir.path(), "acme", "Web", &roles()).unwrap_err(), NO_DRAFT);
    keep_draft(draft());
    assert_eq!(build_recipe(dir.path(), "acme", "Other", &roles()).unwrap_err(), OTHER_PROJECT);
    let fresh = build_recipe(dir.path(), "acme", "Web", &roles()).unwrap();
    assert_eq!((fresh.session_minutes, fresh.after_sign_in.len()), (480, 0), "defaults without a recipe");

    // With a recipe saved, its other settings are kept.
    let mut saved = common::recipe();
    saved.after_sign_in = vec![click(css("#menu"))];
    saved.session_minutes = 60;
    save_recipe(dir.path(), "acme", "Web", &saved).unwrap();
    let kept = build_recipe(dir.path(), "acme", "Web", &roles()).unwrap();
    assert_eq!((kept.session_minutes, kept.after_sign_in.clone()), (60, saved.after_sign_in.clone()));
    assert_eq!(load_recipe(dir.path(), "acme", "Web").unwrap(), Some(saved), "building saves nothing");
    assert!(current_draft().is_some(), "and the draft is still there for another try");
    forget_draft();

    // Pick and Stop with nothing open say so.
    assert!(auto_run_record_sign_in_pick().await.is_err());
    assert!(auto_run_record_sign_in_stop().await.is_err());

    // A Cancel pressed while Start is still opening wins: nothing opens,
    // the recording browser is closed and the recorder is free.
    let claim = RecorderClaim::claim().expect("nothing is recording");
    auto_run_record_cancel().await.unwrap();
    let (closed, spawned) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let err = open_the_recording(claim, about(), fake_recording(ClosesOnDrop(closed.clone()), spawned.clone()))
        .await
        .unwrap_err();
    assert_eq!(err, CANCELLED);
    assert!(!spawned.load(Ordering::SeqCst) && closed.load(Ordering::SeqCst));
    assert!(!recording_is_going() && !sign_in_recording_is_open().await);

    // Once open, it holds the recorder; Pick reaches it; Cancel ends it.
    let claim = RecorderClaim::claim().expect("free again");
    let (closed, picked) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    open_the_recording(claim, about(), fake_recording_seeing_pick(ClosesOnDrop(closed.clone()), picked.clone()))
        .await
        .expect("nothing cancelled this one");
    assert!(recording_is_going() && sign_in_recording_is_open().await);
    assert!(RecorderClaim::claim().is_none(), "a module recording has to wait");
    auto_run_record_sign_in_pick().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !picked.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the recording heard the pick");
    auto_run_record_cancel().await.unwrap();
    assert!(closed.load(Ordering::SeqCst), "its browser is closed");
    assert!(!recording_is_going() && !sign_in_recording_is_open().await);

    // Stop hands back the draft in words and keeps the locators.
    let claim = RecorderClaim::claim().expect("free again");
    open_the_recording(claim, about(), move |claim, stop, _cancel, _pick| -> Listening {
        tokio::spawn(async move {
            while !stop.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            drop(claim);
            let d = draft();
            Captured { steps: d.steps, marker: d.marker, marker_in_menu: d.marker_in_menu, ended: Ended::Stopped { href: String::new() } }
        })
    })
    .await
    .unwrap();
    let view = auto_run_record_sign_in_stop().await.unwrap();
    assert_eq!(view, draft().view());
    let kept = current_draft().expect("kept for the save");
    assert_eq!((kept.organization.as_str(), kept.project.as_str(), kept.steps.len()), ("acme", "Web", 5));
    assert!(!recording_is_going());
    forget_draft();

    // The app exiting ends an open sign-in recording the way Cancel does.
    let claim = RecorderClaim::claim().expect("free again");
    let (closed, spawned) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    open_the_recording(claim, about(), fake_recording(ClosesOnDrop(closed.clone()), spawned.clone())).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), close_autorun_browsers()).await.expect("closing on exit is bounded");
    assert!(closed.load(Ordering::SeqCst));
    assert!(!recording_is_going() && !sign_in_recording_is_open().await);
}

fn about() -> SignInFor {
    SignInFor { organization: "acme".into(), project: "Web".into(), start_url: "https://hr.example.internal/".into() }
}

/// Stands in for the recording browser: says when it has been closed.
struct ClosesOnDrop(Arc<AtomicBool>);

impl Drop for ClosesOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// The listening task, as Start spawns it, minus the page: it owns the
/// browser and the claim, and waits for Cancel.
fn fake_recording(
    browser: ClosesOnDrop,
    spawned: Arc<AtomicBool>,
) -> impl FnOnce(RecorderClaim, Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>) -> Listening {
    move |claim, _stop, cancel, _pick| {
        spawned.store(true, Ordering::SeqCst);
        tokio::spawn(async move {
            while !cancel.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            drop(browser);
            drop(claim);
            Captured { steps: vec![], marker: None, marker_in_menu: false, ended: Ended::Cancelled }
        })
    }
}

/// The same, noting when pick mode is asked for.
fn fake_recording_seeing_pick(
    browser: ClosesOnDrop,
    picked: Arc<AtomicBool>,
) -> impl FnOnce(RecorderClaim, Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>) -> Listening {
    move |claim, _stop, cancel, pick| {
        tokio::spawn(async move {
            while !cancel.load(Ordering::SeqCst) {
                if pick.load(Ordering::SeqCst) {
                    picked.store(true, Ordering::SeqCst);
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            drop(browser);
            drop(claim);
            Captured { steps: vec![], marker: None, marker_in_menu: false, ended: Ended::Cancelled }
        })
    }
}

// ---- review fixes ------------------------------------------------------------

/// A login form laid out in a table: a click on the empty part of the
/// username cell. The cell's accessible name is made of its content, and
/// that includes the typed username - `cell "Username kim"`.
#[test]
fn a_quiet_click_is_never_named_from_content_that_can_hold_a_typed_value() {
    let cell = [node("generic", ""), node("cell", "Username kim"), node("row", "Username kim"), node("table", "")];
    assert_eq!(locator_from_ax(&cell), Some(exact_role("cell", "Username kim")), "what an ordinary click would take");
    assert_eq!(quiet_candidate(&cell), None);
    assert_eq!(quiet_locator_from_ax(&cell, |_| false), None);

    // A link or button with a field inside: never named from itself.
    let wrapped = [node("StaticText", "Username"), node("link", "Username kim")];
    assert_eq!(quiet_candidate(&wrapped), Some(1));
    assert_eq!(quiet_locator_from_ax(&wrapped, |_| true), None);
    assert_eq!(quiet_locator_from_ax(&wrapped, |_| false), Some(exact_role("link", "Username kim")));
    assert_eq!(
        quiet_locator_from_ax(&[node("checkbox", "Remember me")], |_| false),
        Some(exact_role("checkbox", "Remember me"))
    );

    // The hints: a role with an aria-label, never visible words.
    let words = ClickHints {
        tag: "td".into(),
        role: String::new(),
        label: String::new(),
        text: "Username kim".into(),
        ..ClickHints::default()
    };
    assert_eq!(quiet_locator_from_hints(&words), None);
    let labelled = ClickHints {
        tag: "div".into(),
        role: "button".into(),
        label: "Show password".into(),
        text: String::new(),
        ..ClickHints::default()
    };
    assert_eq!(quiet_locator_from_hints(&labelled), Some(exact_role("button", "Show password")));
    let none =
        ClickHints { tag: "div".into(), role: "none".into(), label: "Show".into(), text: String::new(), ..ClickHints::default() };
    assert_eq!(quiet_locator_from_hints(&none), None);
}

#[tokio::test]
async fn a_quiet_click_or_marker_near_a_field_never_carries_what_was_typed() {
    // 0: the username cell; 1: a button with the field inside it; 2: a
    // button with nothing inside it.
    let mut d = page_hooked(
        vec![
            Some(tree(0, "cell", "Username kim")),
            Some(tree(1, "button", "Username kim")),
            Some(tree(2, "button", "Show")),
        ],
        no_evals(),
        vec![1],
        |_| {},
    );
    d.events.push_back(quiet_report("click", 0, "", ""));
    d.events.push_back(quiet_report("click", 1, "", ""));
    d.events.push_back(quiet_report("click", 2, "", ""));
    d.events.push_back(quiet_report("marker", 0, "", ""));
    let mut heard: Vec<RecordingEvent> = vec![];
    let captured =
        listen(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |e| heard.push(e))
            .await;
    assert_eq!(captured.steps, vec![Step::Click(exact_role("button", "Show"))]);
    assert_eq!(captured.marker, None);
    let notes: Vec<&str> = heard.iter().filter(|e| e.kind == "unreadable").map(|e| e.detail.as_str()).collect();
    assert_eq!(notes, vec![UNREADABLE_CLICK, UNREADABLE_CLICK, UNREADABLE_MARKER]);
    for e in &heard {
        assert!(!format!("{e:?}").contains("kim"), "a typed value reached an event: {e:?}");
    }
}

#[test]
fn a_signed_in_check_that_names_the_checking_account_is_refused() {
    // `account()`: username kim, label Administrator.
    let who = account();
    assert_eq!(check_marker_for(&exact_role("link", "Kim"), &who).unwrap_err(), MARKER_NAMES_ACCOUNT);
    assert!(check_marker_for(&exact_role("button", "Account manager for ADMINISTRATOR (x@corp.example)"), &who).is_err());
    assert!(check_marker_for(&exact_role("button", "Sign out"), &who).is_ok());
    assert!(check_marker_for(&css("#marker"), &who).is_ok());
    let mut blank = who.clone();
    blank.username = "  ".into();
    blank.label = String::new();
    assert!(check_marker_for(&exact_role("link", "Anyone"), &blank).is_ok(), "a blank name matches nothing");
    assert!(MARKER_NAMES_ACCOUNT.contains("not your own name"));
}

/// The draft `stateful_app` signs in with, as a recording of it makes it.
fn stateful_draft() -> Draft {
    Draft {
        organization: "acme".into(),
        project: "Web".into(),
        start_url: "https://hr.example.internal/".into(),
        steps: vec![
            Step::Field { target: css("#user"), password: false },
            Step::Field { target: css("#pass"), password: true },
            Step::Click(css("#go")),
        ],
        marker: Some(css("#marker")),
        marker_in_menu: false,
    }
}

#[tokio::test]
async fn a_save_keeps_the_draft_until_a_check_signs_in_then_saves_and_forgets_it() {
    let _claims = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let fields = [choice(FieldRole::Username, ""), choice(FieldRole::Password, "")];

    // A check naming the account is refused before any browser opens.
    let mut named = stateful_draft();
    named.marker = Some(exact_role("link", "Kim"));
    keep_draft(named);
    let opened = AtomicBool::new(false);
    let err = save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async {
        opened.store(true, Ordering::SeqCst);
        Ok::<_, String>((ScriptedDriver::new(|_, _| Ok(json!({}))), ()))
    })
    .await
    .unwrap_err();
    assert_eq!(err, MARKER_NAMES_ACCOUNT);
    assert!(!opened.load(Ordering::SeqCst));
    assert!(current_draft().is_some());

    // A check that fails keeps the draft and saves nothing.
    keep_draft(stateful_draft());
    let (d, _state) = stateful_app(false, Some("#pass"));
    let err = save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async move {
        Ok::<_, String>((d, ()))
    })
    .await
    .unwrap_err();
    assert!(err.starts_with("the check did not sign in"), "{err}");
    assert_eq!(current_draft(), Some(stateful_draft()));
    assert_eq!(load_recipe(dir.path(), "acme", "Web").unwrap(), None);
    assert!(!recording_is_going(), "the check let the recorder go");

    // A check that signs in saves the recipe and forgets the draft.
    let (d, state) = stateful_app(false, None);
    save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async move { Ok::<_, String>((d, ())) })
        .await
        .unwrap();
    assert!(state.typed_password.load(Ordering::SeqCst));
    assert_eq!(current_draft(), None);
    let saved = load_recipe(dir.path(), "acme", "Web").unwrap().expect("saved");
    assert_eq!(saved, stateful_draft().recipe(&fields, None).unwrap());
    assert!(!recording_is_going());
}

/// Records `stateful_draft()` at `recorded_at` and saves it, with the active
/// environment given `env_address` (empty: none) and the project's recipe
/// already `existing` (or not). Answers the recipe on disk afterwards.
async fn record_and_save(env_address: &str, recorded_at: &str, existing: Option<SignInRecipe>) -> SignInRecipe {
    let _claims = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let mut env = v2_lib::environments::active(dir.path()).unwrap();
    env.start_url = env_address.into();
    let known = vec![env.db_id.clone()];
    v2_lib::environments::save_env(dir.path(), env, &known).unwrap();
    if let Some(recipe) = &existing {
        save_recipe(dir.path(), "acme", "Web", recipe).unwrap();
    }
    let fields = [choice(FieldRole::Username, ""), choice(FieldRole::Password, "")];
    let mut draft = stateful_draft();
    draft.start_url = recorded_at.into();
    keep_draft(draft);
    let (d, _state) = stateful_app(false, None);
    save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async move { Ok::<_, String>((d, ())) })
        .await
        .unwrap();
    load_recipe(dir.path(), "acme", "Web").unwrap().expect("saved")
}

fn project_recipe() -> SignInRecipe {
    SignInRecipe {
        start_url: "https://prod.example.internal/".into(),
        allowed_origins: vec!["https://sso.example.internal".into()],
        session_minutes: 90,
        ..stateful_draft().recipe(&[choice(FieldRole::Username, ""), choice(FieldRole::Password, "")], None).unwrap()
    }
}

#[tokio::test]
async fn recording_in_an_environment_with_an_address_keeps_the_projects_own_address() {
    let before = project_recipe();
    let saved = record_and_save("https://qa.example.internal/", "https://qa.example.internal/", Some(before.clone())).await;
    // The address and allowed sites are the project's, not QA's.
    assert_eq!(saved.start_url, "https://prod.example.internal/");
    assert_eq!(saved.allowed_origins, vec!["https://sso.example.internal".to_string()]);
    // What was recorded is saved, and the other settings kept.
    assert_eq!(saved.steps, stateful_draft().recipe(&[choice(FieldRole::Username, ""), choice(FieldRole::Password, "")], None).unwrap().steps);
    assert_eq!(saved.signed_in, css("#marker"));
    assert_eq!(saved.session_minutes, 90);
}

#[tokio::test]
async fn recording_in_an_environment_without_an_address_saves_the_recorded_address() {
    let saved = record_and_save("", "https://hr.example.internal/", Some(project_recipe())).await;
    assert_eq!(saved.start_url, "https://hr.example.internal/");
    // The allowed sites are still the project's, as before.
    assert_eq!(saved.allowed_origins, vec!["https://sso.example.internal".to_string()]);
}

#[tokio::test]
async fn recording_with_no_recipe_yet_saves_the_recorded_address_even_in_an_environment_with_one() {
    let saved = record_and_save("https://qa.example.internal/", "https://qa.example.internal/", None).await;
    assert_eq!(saved.start_url, "https://qa.example.internal/");
}

/// A click on a plain `<span>Username</span>` beside the input in a table
/// cell: the span holds no field, so the page does not mark it quiet and
/// sends its own words - but climbing the tree from it reaches the cell,
/// whose name includes the typed username. It is never the name.
#[tokio::test]
async fn an_ordinary_click_is_never_named_by_a_cell_holding_a_typed_value() {
    let span_in_cell = json!({ "nodes": [
        { "nodeId": "1", "role": { "value": "RootWebArea" }, "name": { "value": "Sign in" }, "childIds": ["2"] },
        { "nodeId": "2", "role": { "value": "row" }, "name": { "value": "Username kim" }, "parentId": "1", "childIds": ["3"] },
        { "nodeId": "3", "role": { "value": "cell" }, "name": { "value": "Username kim" }, "parentId": "2", "childIds": ["4"], "backendDOMNodeId": 70 },
        { "nodeId": "4", "role": { "value": "StaticText" }, "name": { "value": "Username" }, "parentId": "3", "backendDOMNodeId": 50 }
    ] });
    let chain = v2_lib::autorun::recorder::ax_chain(&span_in_cell, 50);
    assert_eq!(locator_from_ax(&chain), Some(exact_role("cell", "Username kim")), "what the module recorder would take");

    // The span is still there: the tree is asked, and the cell refused.
    // Its own words ("Username") are all that can name it.
    let mut d = page_with(vec![Some(span_in_cell.clone())], no_evals());
    d.events.push_back(click_report("click", 0, "Username"));
    // The same, reported with no words at all: it cannot be named.
    d.events.push_back(click_report("click", 0, ""));
    // And as the picked check.
    d.events.push_back(click_report("marker", 0, ""));
    let mut heard: Vec<RecordingEvent> = vec![];
    let captured =
        listen(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(true), &mut |e| heard.push(e))
            .await;
    assert_eq!(
        captured.steps,
        vec![Step::Click(Target::One(LocatorStep { text: Some("Username".into()), exact: true, ..LocatorStep::default() }))]
    );
    assert_eq!(captured.marker, None);
    let notes: Vec<&str> = heard.iter().filter(|e| e.kind == "unreadable").map(|e| e.detail.as_str()).collect();
    assert_eq!(notes, vec![UNREADABLE_CLICK, UNREADABLE_MARKER]);
    for e in &heard {
        assert!(!format!("{e:?}").contains("kim"), "a typed value reached an event: {e:?}");
    }

    // A button beside the field, with nothing inside it, is still named by
    // the tree - ordinary sign-in clicks are buttons and links.
    let mut d = page_with(vec![Some(tree(0, "button", "Next"))], no_evals());
    d.events.push_back(click_report("click", 0, "something else"));
    let captured = capture(&mut d, &AtomicBool::new(true), &AtomicBool::new(false), &AtomicBool::new(false), &mut |_| {}).await;
    assert_eq!(captured.steps, vec![Step::Click(exact_role("button", "Next"))]);
}

/// Notes, when the check's browser is closed (this guard dropped), whether
/// the account was still held.
struct NoteOnClose {
    env: String,
    held: Arc<AtomicBool>,
}

impl Drop for NoteOnClose {
    fn drop(&mut self) {
        self.held.store(v2_lib::autorun::lease::is_held(&self.env, "admin"), Ordering::SeqCst);
    }
}

/// The save's check takes the account lease before its browser opens:
/// refused at once while something else holds the account, and otherwise
/// held until its browser is closed, then let go.
#[tokio::test]
async fn a_saves_check_holds_the_account_until_its_browser_closes() {
    use v2_lib::autorun::lease::{self, Holder};
    let _claims = crate::serial::autorun();
    let _l = crate::serial::account_leases();
    let dir = tempfile::tempdir().unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let env = v2_lib::environments::active_id(dir.path()).unwrap();
    let fields = [choice(FieldRole::Username, ""), choice(FieldRole::Password, "")];

    // Held by the Auto Test browser: refused before any browser opens.
    keep_draft(stateful_draft());
    let browser = lease::try_acquire(&env, "admin", Holder::Browser { slot: 0 }).unwrap();
    let opened = AtomicBool::new(false);
    let err = save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async {
        opened.store(true, Ordering::SeqCst);
        Ok::<_, String>((ScriptedDriver::new(|_, _| Ok(json!({}))), ()))
    })
    .await
    .unwrap_err();
    assert_eq!(err, "the account admin was in use by the Auto Test browser - try again when it is free");
    assert!(!opened.load(Ordering::SeqCst), "a browser was opened for a refused check");
    assert!(!recording_is_going(), "the refused check kept the recorder");
    assert_eq!(current_draft(), Some(stateful_draft()), "the refused check lost the draft");
    drop(browser);

    // Free: held while the check's browser is open, let go once it closes.
    let (d, _state) = stateful_app(false, None);
    let held = Arc::new(AtomicBool::new(false));
    let close = NoteOnClose { env: env.clone(), held: held.clone() };
    save_checked(dir.path(), "acme", "Web", "admin", &fields, &quick(), || async move { Ok::<_, String>((d, close)) })
        .await
        .unwrap();
    assert!(held.load(Ordering::SeqCst), "the account was let go before the check's browser closed");
    assert!(!lease::is_held(&env, "admin"), "the check kept the account after it ended");
}

#[tokio::test]
async fn a_save_set_up_in_another_environment_opens_nothing_and_keeps_the_draft() {
    let _claims = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    v2_lib::environments::load_or_init(dir.path(), None).unwrap();
    save_accounts(dir.path(), &[account()]).unwrap();
    let fields = [choice(FieldRole::Username, ""), choice(FieldRole::Password, "")];
    keep_draft(stateful_draft());
    let opened = AtomicBool::new(false);
    let err = save_checked_in(Some("another"), dir.path(), "acme", "Web", "admin", &fields, &quick(), || async {
        opened.store(true, Ordering::SeqCst);
        Ok::<_, String>((ScriptedDriver::new(|_, _| Ok(json!({}))), ()))
    })
    .await
    .unwrap_err();
    assert_eq!(err, v2_lib::commands::run_environment::ENVIRONMENT_CHANGED);
    assert!(!opened.load(Ordering::SeqCst));
    assert!(current_draft().is_some());
    assert!(load_recipe(dir.path(), "acme", "Web").unwrap().is_none());
    forget_draft();
}

