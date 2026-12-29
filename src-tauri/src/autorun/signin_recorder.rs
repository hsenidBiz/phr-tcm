//! Recording a project's sign-in recipe: the person signs in by hand once
//! in a visible browser, and what they clicked and which fields they typed
//! into become the recipe's steps.
//!
//! A listener added to every document reports, in order: a click on
//! anything that is not a text field; a text field that was typed into
//! (never what was typed - the webview later says which field is the
//! username, the password, or a fixed text); Enter in a field, as the
//! click on its form's sign-in button that Enter stands for; and, while
//! pick mode is on, the one click that says "signed in" - that click is
//! not carried out. A click that opens a menu, or one made with Shift
//! held, is carried out and not picked, so the menu holding Sign out can
//! be opened first.
//!
//! Which locator to build is decided by plain functions, tested without a
//! browser. Nothing here saves anything: the command saves a recipe only
//! after it has signed in with it in a fresh browser.

use super::accounts::Account;
use super::recipe::{has_placeholder, SignInRecipe, PASSWORD, USERNAME};
use super::recorder::{self, exact_role, AxLink, ClickHints, ClickPayload, Ended, CONTAINERS, MAX_CLIMB};
use super::signin::{AFTER_SIGN_IN_STOPPED, MARKER_NEVER_APPEARED, PAGE_DID_NOT_OPEN};
use crate::browser::actions::{execute_in, Action, Policy};
use crate::browser::cdp::{CdpError, Driver};
use crate::browser::locator::{LocatorStep, Target};
use crate::browser::page;
use crate::browser::timing::Timing;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The function the page calls to report: `window.<BINDING>(json)`. Its
/// own binding, so a sign-in report can never be read as a module click.
pub const BINDING: &str = "__tcmRecordSignIn";

/// Added to every new document. Held elements live where the module
/// recorder keeps its own (`__tcmRecHeld`, `__tcmRecDoc`), so the same
/// lookup finds them. A field's value is never read: whether a field was
/// typed into is a flag set by the `input` event, and a field is reported
/// by its attributes and its place in the page. The only click it ever
/// stops is the one made in pick mode (with its press and release).
pub const LISTENER_JS: &str = r#"(() => {
  if (window.__tcmSignInArmed) return;
  window.__tcmSignInArmed = true;
  const doc = Math.random().toString(36).slice(2) + Date.now().toString(36);
  const held = [];
  window.__tcmRecDoc = doc;
  window.__tcmRecHeld = held;
  // Typed-into flags, one per field: set by `input`, cleared once the
  // field is reported. A flag, never the field's contents.
  const typed = new WeakMap();
  const TEXT_TYPES = ['text', 'email', 'password', 'search', 'tel', 'url', 'number'];
  let enterButton = null;
  let enterAt = 0;
  const clean = (s) => String(s || '').replace(/\s+/g, ' ').trim().slice(0, 200);
  const raw = (el, n) => String(el.getAttribute(n) || '');
  const send = (p) => {
    p.doc = doc;
    try { window.__tcmRecordSignIn(JSON.stringify(p)); } catch (_) {}
  };
  const hold = (el) => { held.push(el); return held.length - 1; };
  const elementOf = (t) => (t instanceof Element ? t : (t && t.parentElement));
  const entryOf = (t) => {
    let el = elementOf(t);
    if (!el) return null;
    if (el.isContentEditable) {
      while (el.parentElement && el.parentElement.isContentEditable) el = el.parentElement;
      return el;
    }
    if (el.tagName === 'TEXTAREA') return el;
    if (el.tagName === 'INPUT' && TEXT_TYPES.includes(String(el.type).toLowerCase())) return el;
    return null;
  };
  const isPassword = (el) => el.tagName === 'INPUT' && String(el.type).toLowerCase() === 'password';
  // Stops what the page would do with an event: used for the picked
  // click, and only while pick mode is on.
  const hush = (e) => {
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  const clicked = (ev, el, menu) => {
    const near = el.closest('a,button,summary,[role]') || el;
    // A click on, or around, anything a person can type into is QUIET: no
    // words from the page at all, and Rust names it only from a node with
    // no field inside it - a region's name or text can carry what was
    // typed there.
    const quiet = el.isContentEditable || near.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)
      || !!near.querySelector('input,textarea,select,[contenteditable]');
    send({
      ev: ev,
      i: hold(el),
      quiet: quiet,
      menu: !!menu,
      tag: near.tagName.toLowerCase(),
      role: near.getAttribute('role') || '',
      label: clean(near.getAttribute('aria-label')),
      text: quiet ? '' : clean(near.innerText || near.textContent),
    });
  };
  const field = (el) => {
    typed.set(el, false);
    send({
      ev: 'field',
      i: hold(el),
      tag: el.tagName.toLowerCase(),
      password: isPassword(el),
      id: raw(el, 'id'),
      name: raw(el, 'name'),
      placeholder: raw(el, 'placeholder'),
    });
  };
  document.addEventListener('input', (e) => {
    if (!e.isTrusted) return;
    const el = entryOf(e.target);
    if (el) typed.set(el, true);
  }, true);
  const typedAway = (e) => {
    if (!e.isTrusted) return;
    const el = entryOf(e.target);
    if (el && typed.get(el)) field(el);
  };
  document.addEventListener('change', typedAway, true);
  document.addEventListener('focusout', typedAway, true);
  document.addEventListener('keydown', (e) => {
    if (!e.isTrusted || e.key !== 'Enter' || e.isComposing) return;
    const el = entryOf(e.target);
    if (!el || el.tagName !== 'INPUT') return;
    if (typed.get(el)) field(el);
    // Whether this Enter sends the form is known only once the page has
    // had it: a page that moves to the next field on Enter cancels it. So
    // the click is decided after the event - where it bubbles back to the
    // window, or on the next turn if the page stopped it on the way.
    let decided = false;
    const decide = () => {
      if (decided) return;
      decided = true;
      window.removeEventListener('keydown', afterPage);
      if (e.defaultPrevented) {
        enterButton = null;
        return;
      }
      const form = el.form || el.closest('form');
      const button = form && form.querySelector('button[type=submit],input[type=submit],button:not([type])');
      if (!button) {
        send({ ev: 'no_submit' });
        return;
      }
      enterButton = button;
      enterAt = Date.now();
      clicked('click', button);
    };
    const afterPage = (ev) => { if (ev === e) decide(); };
    window.addEventListener('keydown', afterPage);
    setTimeout(decide, 0);
  }, true);
  // While picking, a click that opens a menu - or any click with Shift
  // held - is carried out, and is neither recorded nor picked: the person
  // can open the menu that holds Sign out.
  const OPENER = '[aria-haspopup]:not([aria-haspopup="false"]),[aria-expanded="false"],[data-toggle="dropdown"],[data-bs-toggle="dropdown"]';
  const IN_MENU = '[role="menu"],.dropdown-menu';
  // A list or menu container. The climb for an opener never crosses one: an
  // item inside a submenu (a Sign out) is not taken for the toggle of the
  // element that merely holds its list. The element clicked can still be an
  // opener itself (a submenu's own toggle).
  const BOX = 'ul,ol,[role="menubar"],[role="group"],[role="listbox"],[role="menu"],.dropdown-menu';
  // Once the check is picked, the menu is usually still open, and the click
  // that closes it is on an opener that now says it is open.
  const OPEN = '[aria-expanded="true"]';
  const opensMenu = (el, closing) => {
    for (let n = el, up = 0; n && up <= 3; n = n.parentElement, up++) {
      if (n.matches(IN_MENU)) return false;
      const opener = n.matches(OPENER) || (!!closing && n.matches(OPEN));
      if (n === el) {
        if (opener) return true;
        if (n.matches(BOX)) return false;
      } else {
        if (n.matches(BOX)) return false;
        if (opener) return true;
      }
    }
    return false;
  };
  const letThrough = (e, closing) => {
    const el = elementOf(e.target);
    return e.shiftKey || (!!el && opensMenu(el, closing));
  };
  // A click was let through since the last pick: what is picked next was
  // reached through a menu.
  let opened = false;
  // The check has been picked: clicks that open or close a menu are still
  // carried out and not recorded, as the person closes the menu they used.
  let picked = false;
  // The list or menu container the last in-menu pick sat in: a pick again
  // inside it, while it still shows, is in the menu too.
  let pickBox = null;
  const inOpenMenu = (el) => {
    if (el.closest(IN_MENU)) return true;
    return !!pickBox && pickBox.contains(el) && pickBox.getClientRects().length > 0;
  };
  // Decided on the press, from the press's own target and Shift state, and
  // kept for the release and the click that belong to it.
  let press = null;
  // While pick mode is on, the press and release of the picked click are
  // stopped too: a menu or Sign out wired to them would act otherwise. A
  // press that belongs to a let-through click is left alone.
  const pressWhilePicking = (e) => {
    if (!e.isTrusted || !window.__tcmRecPick) return;
    if (e.type === 'pointerdown' || e.type === 'mousedown') press = letThrough(e);
    if (!(press === null ? letThrough(e) : press)) hush(e);
  };
  for (const kind of ['pointerdown', 'mousedown', 'pointerup', 'mouseup']) {
    document.addEventListener(kind, pressWhilePicking, true);
  }
  for (const kind of ['contextmenu', 'dragstart']) {
    document.addEventListener(kind, () => { press = null; }, true);
  }
  document.addEventListener('click', (e) => {
    if (!e.isTrusted) return;
    // A keyboard click (detail 0) has no press of its own: a press left
    // over from a pointer that never clicked must not decide it.
    const decided = e.detail > 0 ? press : null;
    press = null;
    const el = elementOf(e.target);
    if (!el) return;
    const fromEnter = enterButton && Date.now() - enterAt < 2000 && (el === enterButton || enterButton.contains(el));
    enterButton = null;
    if (fromEnter) return;
    if (window.__tcmRecPick) {
      if (decided === null ? letThrough(e) : decided) { opened = true; return; }
      window.__tcmRecPick = false;
      hush(e);
      const inMenu = opened || inOpenMenu(el);
      clicked('marker', el, inMenu);
      pickBox = inMenu ? el.closest(BOX) : null;
      opened = false;
      picked = true;
      return;
    }
    if (picked && letThrough(e, true)) return;
    if (entryOf(el)) return;
    const label = el.closest('label');
    if (label && label.control && label.control !== el && !label.control.contains(el)) return;
    clicked('click', el);
  }, true);
})()"#;

/// Pick mode on, on whatever document is open now.
pub const PICK_ON_JS: &str = "window.__tcmRecPick = true";
/// Pick mode off: a marker arrived.
pub const PICK_OFF_JS: &str = "window.__tcmRecPick = false";

const POLL: Duration = Duration::from_millis(250);

/// The roles a text field has in the accessibility tree.
const FIELD_ROLES: [&str; 4] = ["textbox", "searchbox", "combobox", "spinbutton"];

pub const UNREADABLE_CLICK: &str = "that click could not be named - click the words of the button or link itself";
pub const UNREADABLE_FIELD: &str =
    "a field you typed into could not be named - it has no label, id, name or placeholder to find it by";
pub const UNREADABLE_MARKER: &str =
    "that click could not be named - press I'm signed in again and click something with words on it";
pub const NO_SUBMIT: &str =
    "Enter was pressed where there is no sign-in button to click instead - record again, and click the sign-in button rather than pressing Enter";
pub const NO_STEPS: &str =
    "nothing was recorded - sign in by clicking and typing in the recording browser, then press Finish";
pub const NO_MARKER: &str =
    "there is no signed-in check - press I'm signed in, then click Sign out, or something every signed-in account sees";
pub const MARKER_NAMES_ACCOUNT: &str =
    "the signed-in check names the account it was recorded with, so it would fail for every other account - record again and pick Sign out, or something every signed-in account sees - not your own name";

/// Roles a quiet click (one on or around a field) may be named by: the
/// ones a menu is made of, and the controls named by their own label.
const QUIET_ROLES: [&str; 8] = ["link", "button", "menuitem", "tab", "treeitem", "checkbox", "radio", "switch"];

/// `this` is an element: whether anything inside it can be typed into or
/// chosen from - its accessible name could then carry what was typed.
pub const HAS_FIELD_INSIDE_JS: &str =
    "function() { return !!this.querySelector('input,textarea,select,[contenteditable]'); }";

/// What the listener read about a text field: its attributes, never its
/// value.
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
#[serde(default)]
pub struct FieldHints {
    pub tag: String,
    pub password: bool,
    pub id: String,
    pub name: String,
    pub placeholder: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct FieldPayload {
    pub doc: String,
    pub i: u32,
    #[serde(flatten)]
    pub hints: FieldHints,
}

/// A click, or the picked marker, as the sign-in listener reports it.
/// `quiet`: it was on or around a text field, so the page sent no words
/// and it is named only from something with no field inside.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct SignInClick {
    #[serde(default)]
    pub quiet: bool,
    /// Only on a marker report: the pick was inside a menu.
    #[serde(default)]
    pub menu: bool,
    #[serde(flatten)]
    pub click: ClickPayload,
}

/// One report from the page.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(tag = "ev", rename_all = "snake_case")]
pub enum Report {
    Click(SignInClick),
    Field(FieldPayload),
    Marker(SignInClick),
    NoSubmit {},
}

/// One recorded step.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Click(Target),
    Field { target: Target, password: bool },
}

impl Step {
    pub fn target(&self) -> &Target {
        match self {
            Step::Click(t) | Step::Field { target: t, .. } => t,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Captured {
    pub steps: Vec<Step>,
    /// The signed-in check, once one was picked. A later pick replaces it.
    pub marker: Option<Target>,
    /// The picked check was inside a menu. Follows the last pick.
    pub marker_in_menu: bool,
    pub ended: Ended,
}

/// What `capture` tells its caller as it goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen<'a> {
    /// A step was added; its 1-based position.
    Step(u32, &'a Step),
    Marker(&'a Target, bool),
    Unreadable(&'a str),
}

/// CSS.escape (CSSOM), for an id written as `#id`.
pub fn css_escape(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let code = c as u32;
        if c == '\0' {
            out.push('\u{FFFD}');
        } else if (1..=0x1f).contains(&code)
            || code == 0x7f
            || (i == 0 && c.is_ascii_digit())
            || (i == 1 && c.is_ascii_digit() && chars[0] == '-')
        {
            out.push_str(&format!("\\{code:x} "));
        } else if i == 0 && c == '-' && chars.len() == 1 {
            out.push_str("\\-");
        } else if code >= 0x80 || c == '-' || c == '_' || c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            out.push('\\');
            out.push(c);
        }
    }
    out
}

/// A CSS string in double quotes, for an attribute's value.
pub fn css_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0' => out.push('\u{FFFD}'),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\{:x} ", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The CSS a field is found by when the accessibility tree cannot name
/// it: its id, else its name, else "the password field", else its
/// placeholder. Built from attributes only.
pub fn field_css(h: &FieldHints) -> Option<String> {
    let tag = if h.tag.trim().is_empty() { "input".to_string() } else { h.tag.trim().to_ascii_lowercase() };
    if !h.id.trim().is_empty() {
        return Some(format!("#{}", css_escape(&h.id)));
    }
    if !h.name.trim().is_empty() {
        return Some(format!("{tag}[name={}]", css_string(&h.name)));
    }
    if h.password {
        return Some("input[type=\"password\"]".to_string());
    }
    if !h.placeholder.trim().is_empty() {
        return Some(format!("{tag}[placeholder={}]", css_string(&h.placeholder)));
    }
    None
}

/// The field's own accessibility node, when it is a text field with a
/// name: `textbox "Email"`, matched exactly the way a recorded click is.
pub fn field_locator_from_ax(chain: &[AxLink]) -> Option<Target> {
    let own = chain.iter().find(|n| !n.ignored)?;
    let name = own.name.split_whitespace().collect::<Vec<_>>().join(" ");
    (FIELD_ROLES.contains(&own.role.as_str()) && !name.is_empty()).then(|| exact_role(&own.role, &name))
}

/// Where in `chain` a quiet click may take its name: the nearest named
/// node with one of `QUIET_ROLES`, never past a container. Any other node
/// - a `cell`, a `row`, a generic wrapper - is skipped: its name can be
/// made of its content, and that content can include a field's value.
pub fn quiet_candidate(chain: &[AxLink]) -> Option<usize> {
    chain
        .iter()
        .enumerate()
        .take_while(|(_, n)| !CONTAINERS.contains(&n.role.as_str()))
        .filter(|(_, n)| !n.ignored)
        .take(MAX_CLIMB)
        .find(|(_, n)| QUIET_ROLES.contains(&n.role.as_str()) && !collapse(&n.name).is_empty())
        .map(|(i, _)| i)
}

/// A quiet click's locator from the tree: the candidate, unless
/// `field_inside` says a field sits inside it.
pub fn quiet_locator_from_ax(chain: &[AxLink], field_inside: impl Fn(usize) -> bool) -> Option<Target> {
    let i = quiet_candidate(chain)?;
    (!field_inside(i)).then(|| exact_role(&chain[i].role, &chain[i].name))
}

/// A quiet click's locator from what the page read: a role attribute
/// with an aria-label - words an author wrote - and never visible text.
pub fn quiet_locator_from_hints(h: &ClickHints) -> Option<Target> {
    let role = h.role.split_whitespace().next().filter(|r| !["none", "presentation"].contains(r))?;
    let label = collapse(&h.label);
    (!label.is_empty()).then(|| exact_role(role, &label))
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Refuse a signed-in check that names the checking account: the recipe
/// signs in every account, and the others would never see it.
pub fn check_marker_for(marker: &Target, who: &Account) -> Result<(), String> {
    let words = marker.describe().to_lowercase();
    let names = [who.username.trim(), who.label.trim()];
    if names.iter().any(|n| !n.is_empty() && words.contains(&n.to_lowercase())) {
        return Err(MARKER_NAMES_ACCOUNT.to_string());
    }
    Ok(())
}

/// Whether the element behind a tree node has a field inside it. Fails
/// closed: anything that cannot be asked counts as yes.
async fn field_inside<D: Driver>(d: &mut D, backend: Option<i64>) -> bool {
    let Some(backend) = backend else { return true };
    let Ok(handle) = page::resolve_backend(d, backend).await else { return true };
    !matches!(page::call_value(d, &handle, HAS_FIELD_INSIDE_JS, &[]).await, Ok(serde_json::Value::Bool(false)))
}

/// The locator for a reported click or marker. From the accessibility
/// tree, EVERY one is named only by a `QUIET_ROLES` node with no field
/// inside: a plain `<span>Username</span>` beside the input in a table
/// cell is not quiet, yet climbing from it reaches `cell "Username kim"`.
/// When the tree gives nothing, a quiet click falls back to its role and
/// aria-label; an ordinary one to the page's hints as a module click does,
/// whose words come from an element with no field inside it (the page
/// marks it quiet otherwise). Else it cannot be named.
pub async fn locate_click<D: Driver>(d: &mut D, reported: &SignInClick) -> Result<Target, ()> {
    let click = &reported.click;
    if let Ok(Some(nodes)) = recorder::held_ax_nodes(d, &click.doc, click.i).await {
        let chain: Vec<AxLink> = nodes.iter().map(|(link, _)| link.clone()).collect();
        if let Some(i) = quiet_candidate(&chain) {
            let inside = field_inside(d, nodes[i].1).await;
            if let Some(t) = quiet_locator_from_ax(&chain, |_| inside) {
                return Ok(t);
            }
        }
    }
    if reported.quiet {
        quiet_locator_from_hints(&click.hints).ok_or(())
    } else {
        recorder::locator_from_hints(&click.hints).ok_or(())
    }
}

/// A check picked inside a menu is named by its words: a closed menu is
/// out of the accessibility tree, so a role locator would never be found
/// at replay. `None` for a quiet pick or words that are empty or too long.
pub fn menu_marker_from_hints(reported: &SignInClick) -> Option<Target> {
    if reported.quiet {
        return None;
    }
    let text = collapse(&reported.click.hints.text);
    if text.is_empty() || text.chars().count() > recorder::MAX_HINT_TEXT {
        return None;
    }
    Some(Target::One(LocatorStep { text: Some(text), exact: true, ..LocatorStep::default() }))
}

/// The locator for a picked check: its words when it was inside a menu
/// and has some, else what `locate_click` gives.
pub async fn locate_marker<D: Driver>(d: &mut D, reported: &SignInClick) -> Result<Target, ()> {
    if reported.menu {
        if let Some(t) = menu_marker_from_hints(reported) {
            return Ok(t);
        }
    }
    locate_click(d, reported).await
}

pub fn field_locator_from_hints(h: &FieldHints) -> Option<Target> {
    field_css(h).map(|css| Target::One(LocatorStep { css: Some(css), ..LocatorStep::default() }))
}

/// Start listening: the binding and the listener on every new document.
/// The first document is opened after this, so it is listened on too.
pub async fn arm<D: Driver>(d: &mut D) -> Result<(), CdpError> {
    d.call("Runtime.enable", json!({})).await?;
    d.call("Runtime.addBinding", json!({ "name": BINDING })).await?;
    d.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": LISTENER_JS })).await?;
    Ok(())
}

/// Nobody signed in, listening, and at the start address. The words of a
/// failure go to the log - a navigate that would not load names its
/// address - and the person gets a fixed sentence.
pub async fn prepare<D: Driver>(d: &mut D, start_url: &str, timing: &Timing) -> Result<(), String> {
    let origins: Vec<String> = super::recipe::origin_of(start_url).into_iter().collect();
    if let Err(e) = crate::browser::session::clear(d, &origins).await {
        crate::applog::warn(format!("sign-in recording: the browser could not be cleared: {e}"));
        return Err(WOULD_NOT_LISTEN.to_string());
    }
    if let Err(e) = arm(d).await {
        crate::applog::warn(format!("sign-in recording: the listener could not be added: {e}"));
        return Err(WOULD_NOT_LISTEN.to_string());
    }
    let out = execute_in(d, &Action::Navigate { url: start_url.to_string() }, timing, &Policy::only(origins)).await;
    if !out.ok {
        crate::applog::warn(format!("sign-in recording: the start address did not open: {}", out.detail));
        return Err(if out.harness { WOULD_NOT_LISTEN } else { START_DID_NOT_OPEN }.to_string());
    }
    // The document that opened already has the listener; running it once
    // more is harmless (it arms once per document) and covers a browser
    // that loaded it before the script was registered.
    let _ = page::eval_value(d, LISTENER_JS).await;
    Ok(())
}

pub const CHECK_ON_SIGN_IN_PAGE: &str = "the signed-in check is already on the sign-in page, so it cannot tell a signed-in page from the sign-in page - show how you sign out from a different menu item";

/// Before a recipe whose check is kept inside a menu is tried: the check is
/// looked for on the sign-in page itself, with nobody signed in. A match
/// there (a menu a shared page hides but still holds) would read a wrong
/// password as signed in, so the recipe is refused with a sentence. A recipe
/// whose check must be visible needs no such look.
pub async fn refuse_check_on_start_page<D: Driver>(d: &mut D, recipe: &SignInRecipe, timing: &Timing) -> Result<(), String> {
    if !recipe.signed_in_in_menu {
        return Ok(());
    }
    let go = Action::Navigate { url: recipe.start_url.clone() };
    let out = execute_in(d, &go, timing, &Policy::only(recipe.origins())).await;
    if !out.ok {
        // The sign-in's own run reports a start page that will not open.
        crate::applog::warn(format!("sign-in recording: the start page did not open for the first look: {}", out.detail));
        return Ok(());
    }
    let look = timing.expect_ms.min(1500);
    if crate::browser::expect::expect(d, &recipe.signed_in, recipe.signed_in_check(), look, timing.poll_ms).await.ok {
        return Err(CHECK_ON_SIGN_IN_PAGE.to_string());
    }
    Ok(())
}

pub const WOULD_NOT_LISTEN: &str =
    "the browser would not report what you do - try again, and see Settings, Logs if it keeps happening";
pub const START_DID_NOT_OPEN: &str =
    "the start address did not open - check it, and see Settings, Logs for the details";

/// The next report, waiting up to `wait`. `Ok(None)` when there was none,
/// it was another binding's call, or it could not be read.
pub async fn next_report<D: Driver>(d: &mut D, wait: Duration) -> Result<Option<Report>, CdpError> {
    match d.wait_event("Runtime.bindingCalled", wait).await {
        Ok(ev) => {
            if ev.params["name"].as_str() != Some(BINDING) {
                return Ok(None);
            }
            Ok(serde_json::from_str::<Report>(ev.params["payload"].as_str().unwrap_or("")).ok())
        }
        Err(CdpError::Timeout { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The locator for a reported field: the accessibility tree while the
/// field is still there, else its attributes.
pub async fn locate_field<D: Driver>(d: &mut D, field: &FieldPayload) -> Result<Target, String> {
    if let Ok(Some(chain)) = recorder::held_ax_chain(d, &field.doc, field.i).await {
        if let Some(t) = field_locator_from_ax(&chain) {
            return Ok(t);
        }
    }
    field_locator_from_hints(&field.hints).ok_or_else(|| UNREADABLE_FIELD.to_string())
}

/// A field reported again straight after itself (typed into, left, and
/// typed into again) is one step, not two.
fn repeats_last(steps: &[Step], target: &Target) -> bool {
    matches!(steps.last(), Some(Step::Field { target: t, .. }) if t == target)
}

/// Collect steps until `cancel`, a closed browser, or `stop`. While `pick`
/// is set, pick mode is put back on the page each time round - a page
/// change while it is armed would otherwise lose it - until a marker
/// arrives, which turns it off on both sides.
pub async fn capture<D: Driver>(
    d: &mut D,
    stop: &AtomicBool,
    cancel: &AtomicBool,
    pick: &AtomicBool,
    on: &mut (dyn FnMut(Seen) + Send),
) -> Captured {
    let mut steps: Vec<Step> = vec![];
    let mut marker: Option<Target> = None;
    let mut marker_in_menu = false;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Captured { steps, marker, marker_in_menu, ended: Ended::Cancelled };
        }
        match next_report(d, POLL).await {
            Ok(Some(report)) => {
                match report {
                    Report::Click(click) => match locate_click(d, &click).await {
                        Ok(t) => {
                            steps.push(Step::Click(t));
                            on(Seen::Step(steps.len() as u32, steps.last().expect("just pushed")));
                        }
                        Err(_) => on(Seen::Unreadable(UNREADABLE_CLICK)),
                    },
                    Report::Field(field) => match locate_field(d, &field).await {
                        Ok(t) if repeats_last(&steps, &t) => {}
                        Ok(t) => {
                            steps.push(Step::Field { target: t, password: field.hints.password });
                            on(Seen::Step(steps.len() as u32, steps.last().expect("just pushed")));
                        }
                        Err(why) => on(Seen::Unreadable(&why)),
                    },
                    Report::Marker(click) => {
                        pick.store(false, Ordering::SeqCst);
                        let _ = page::eval_value(d, PICK_OFF_JS).await;
                        match locate_marker(d, &click).await {
                            Ok(t) => {
                                marker = Some(t);
                                marker_in_menu = click.menu;
                                on(Seen::Marker(marker.as_ref().expect("just set"), marker_in_menu));
                            }
                            Err(_) => on(Seen::Unreadable(UNREADABLE_MARKER)),
                        }
                    }
                    Report::NoSubmit {} => on(Seen::Unreadable(NO_SUBMIT)),
                }
                continue;
            }
            Err(CdpError::Closed) | Err(CdpError::Transport(_)) => {
                return Captured { steps, marker, marker_in_menu, ended: Ended::Closed };
            }
            Ok(None) => {}
            Err(_) => tokio::time::sleep(POLL).await,
        }
        if stop.load(Ordering::SeqCst) {
            return Captured { steps, marker, marker_in_menu, ended: Ended::Stopped { href: String::new() } };
        }
        if pick.load(Ordering::SeqCst) {
            // Best effort: a page between documents refuses, and the next
            // round tries again.
            let _ = page::eval_value(d, PICK_ON_JS).await;
        }
    }
}

/// A finished recording's steps and marker, or why there are none.
pub fn finish(captured: Captured) -> Result<(Vec<Step>, Option<Target>, bool), String> {
    match captured.ended {
        Ended::Cancelled => Err(recorder::CANCELLED.to_string()),
        Ended::Closed => Err(recorder::BROWSER_CLOSED.to_string()),
        Ended::Stopped { .. } => {
            if captured.steps.is_empty() {
                return Err(NO_STEPS.to_string());
            }
            Ok((captured.steps, captured.marker, captured.marker_in_menu))
        }
    }
}

/// What a field step fills in.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum FieldRole {
    Username,
    Password,
    Text,
}

/// The review's choice for one field step, in the order the fields were
/// recorded. `text` is the fixed text, for `text` only.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct FieldChoice {
    pub role: FieldRole,
    #[serde(default)]
    pub text: String,
}

/// One recorded step as the dialog shows it: locator words only. There is
/// no value to show - none was ever read.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct DraftStepView {
    /// "click" or "field"
    pub kind: String,
    pub readable: String,
    pub password: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct SignInDraftView {
    pub steps: Vec<DraftStepView>,
    /// The signed-in check in words; empty when none was picked.
    pub marker: String,
    /// The check was picked inside a menu. True only with a marker.
    pub marker_in_menu: bool,
}

/// A finished recording, kept in memory between Finish and a save that
/// works. The webview only ever sees `view()`; the locators stay here.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub organization: String,
    pub project: String,
    pub start_url: String,
    pub steps: Vec<Step>,
    pub marker: Option<Target>,
    pub marker_in_menu: bool,
}

pub fn step_view(step: &Step) -> DraftStepView {
    match step {
        Step::Click(t) => DraftStepView { kind: "click".into(), readable: t.describe(), password: false },
        Step::Field { target, password } => {
            DraftStepView { kind: "field".into(), readable: target.describe(), password: *password }
        }
    }
}

impl Draft {
    pub fn view(&self) -> SignInDraftView {
        SignInDraftView {
            steps: self.steps.iter().map(step_view).collect(),
            marker: self.marker.as_ref().map(Target::describe).unwrap_or_default(),
            marker_in_menu: self.marker.is_some() && self.marker_in_menu,
        }
    }

    pub fn field_count(&self) -> usize {
        self.steps.iter().filter(|s| matches!(s, Step::Field { .. })).count()
    }

    /// The recipe this recording makes with the review's field choices.
    /// `after_sign_in`, `allowed_origins` and `session_minutes` are kept
    /// from the project's recipe when it has one: a recording records only
    /// the sign-in itself.
    pub fn recipe(&self, fields: &[FieldChoice], existing: Option<&SignInRecipe>) -> Result<SignInRecipe, String> {
        if self.steps.is_empty() {
            return Err(NO_STEPS.to_string());
        }
        let signed_in = self.marker.clone().ok_or_else(|| NO_MARKER.to_string())?;
        if fields.len() != self.field_count() {
            return Err("the field choices do not match the recording - record it again".to_string());
        }
        let mut choices = fields.iter();
        let mut steps = vec![];
        for (n, step) in self.steps.iter().enumerate() {
            let action = match step {
                Step::Click(t) => Action::Click { selector: t.clone() },
                Step::Field { target, .. } => {
                    let choice = choices.next().expect("counted above");
                    let value = match choice.role {
                        FieldRole::Username => USERNAME.to_string(),
                        FieldRole::Password => PASSWORD.to_string(),
                        FieldRole::Text => {
                            if choice.text.trim().is_empty() {
                                return Err(format!(
                                    "step {}: type the fixed text, or choose Username or Password",
                                    n + 1
                                ));
                            }
                            if has_placeholder(&choice.text) {
                                return Err(format!(
                                    "step {}: fixed text cannot hold {{{{username}}}} or {{{{password}}}} - choose Username or Password instead",
                                    n + 1
                                ));
                            }
                            choice.text.clone()
                        }
                    };
                    Action::Fill { selector: target.clone(), value, sensitive: false }
                }
            };
            steps.push(super::recipe::RecipeStep::Do(action));
        }
        let recipe = SignInRecipe {
            start_url: self.start_url.clone(),
            steps,
            after_sign_in: existing.map(|r| r.after_sign_in.clone()).unwrap_or_default(),
            menu_preferences: existing.and_then(|r| r.menu_preferences.clone()),
            modes: existing.map(|r| r.modes.clone()).unwrap_or_default(),
            password_reset: existing.and_then(|r| r.password_reset.clone()),
            close_when_shown: existing.map(|r| r.close_when_shown.clone()).unwrap_or_default(),
            wait_while_shown: existing.map(|r| r.wait_while_shown.clone()).unwrap_or_default(),
            home_ready: existing.and_then(|r| r.home_ready.clone()),
            signed_in,
            signed_in_in_menu: self.marker_in_menu,
            allowed_origins: existing.map(|r| r.allowed_origins.clone()).unwrap_or_default(),
            session_minutes: existing.map(|r| r.session_minutes).unwrap_or(480),
        };
        recipe.validate()?;
        Ok(recipe)
    }
}

pub const CHECK_BROWSER_SILENT: &str =
    "the check could not finish: the browser did not respond - try again, and see Settings, Logs if it keeps happening";
pub const CHECK_START_DID_NOT_OPEN: &str =
    "the check could not open the start address - check it, and see Settings, Logs for the details";

/// The dialog's sentence for a check that did not sign in, from
/// `sign_in`'s own (already redacted) words. The start address is never
/// named; the step that stopped is.
pub fn check_failure(detail: &str, harness: bool) -> String {
    if harness {
        return CHECK_BROWSER_SILENT.to_string();
    }
    if detail.starts_with(PAGE_DID_NOT_OPEN) {
        return CHECK_START_DID_NOT_OPEN.to_string();
    }
    if let Some((_, rest)) = detail.split_once(AFTER_SIGN_IN_STOPPED) {
        return format!(
            "the recorded sign-in worked, but the recipe's after-sign-in steps did not - nothing was saved. After-sign-in step {rest}"
        );
    }
    if detail.starts_with(MARKER_NEVER_APPEARED) {
        return format!(
            "the recorded steps ran, but the signed-in check never appeared - nothing was saved. Check the account's username and password, or pick a different signed-in check ({})",
            detail.trim_start_matches(MARKER_NEVER_APPEARED).split(" never appeared").next().unwrap_or("")
        );
    }
    format!("the check did not sign in - nothing was saved: {detail}")
}
