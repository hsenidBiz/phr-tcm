//! The application's menu preferences, set by the app itself after a
//! sign-in. An area is recorded with its menu drawn one way (grouped, say,
//! or flat); an account signed in with the other draws a different menu, and
//! the area's clicks find nothing. The project's recipe names the dialog
//! (`MenuPreferences`) and the area keeps the values in force when it was
//! saved (`ModulePath::preferences`); here the dialog is read and, only
//! where an account differs, changed.

use super::nav::{load_home, Home};
use super::recipe::{MenuMode, MenuPreferences};
use super::signin;
use crate::browser::actions::{execute_in, settle_within, Action, ActionOutcome, Policy, SettleFor, Settled};
use crate::browser::cdp::Driver;
use crate::browser::expect::{expect, Check};
use crate::browser::input::clickable_now;
use crate::browser::locator::{resolve, Target};
use crate::browser::net_record::LONG_LIVED;
use crate::browser::page;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// `this` is a setting's control, a checkbox or a switch: on when it is
/// checked, or says `aria-checked="true"`.
pub const CONTROL_STATE_JS: &str =
    "function() { return this.checked === true || this.getAttribute('aria-checked') === 'true'; }";

/// Set on the page before the dialog is closed: a page that reloads after a
/// change loses it, which is how the wait for the reload knows.
const RELOAD_SENTINEL_SET_JS: &str = "window.__tcmMenuSetup = true";
const RELOAD_SENTINEL_KEPT_JS: &str = "window.__tcmMenuSetup === true";

/// How long the page is given to reload after a change before the sign-in
/// marker is waited for anyway: a page that updates its menu without a
/// reload never lets go of the sentinel.
const RELOAD_WAIT_MS: u64 = 5_000;

/// How long a page that saves on the change itself is given to start its
/// reload before the dialog is taken to be one that waits to be closed.
const RELOAD_GRACE_MS: u64 = 1_500;

const DOCUMENT_STATE_JS: &str = "document.readyState";

/// The longest a document is waited for before a control is read in it.
const READY_WAIT_MS: u64 = 5_000;

/// The longest the close click waits after a change: a reload that arrives
/// late takes the dialog with it, and the click must not wait out an
/// action's whole time for a control that is gone.
const CLOSE_AFTER_CHANGE_MS: u64 = 2_000;

/// Wait, briefly at most, for the document to be ready: a `read_closed`
/// control is drawn unset and given its value once it is.
async fn document_ready(d: &mut impl Driver, timing: &Timing) {
    let limit = Instant::now() + Duration::from_millis(timing.nav_ms.min(READY_WAIT_MS));
    while Instant::now() < limit {
        match page::eval_value(d, DOCUMENT_STATE_JS).await {
            Ok(v) if !matches!(v.as_str(), Some("loading" | "interactive")) => return,
            _ => d.idle(Duration::from_millis(timing.poll_ms)).await,
        }
    }
}

async fn click(d: &mut impl Driver, target: &Target, timing: &Timing) -> ActionOutcome {
    execute_in(d, &Action::Click { selector: target.clone() }, timing, &Policy::open().as_runner()).await
}

/// Click each of `open`, in order.
async fn open_dialog(d: &mut impl Driver, prefs: &MenuPreferences, timing: &Timing) -> Result<(), String> {
    for (i, target) in prefs.open.iter().enumerate() {
        let out = click(d, target, timing).await;
        if !out.ok {
            return Err(format!("the preferences dialog would not open (click {}: {})", i + 1, out.detail));
        }
    }
    Ok(())
}

async fn close_dialog(d: &mut impl Driver, prefs: &MenuPreferences, timing: &Timing) -> Result<(), String> {
    let out = click(d, &prefs.close, timing).await;
    if out.ok {
        Ok(())
    } else {
        Err(format!("the preferences dialog would not close ({})", out.detail))
    }
}

/// One control's state, `None` when it is not in the page. A control the
/// page holds twice is an error: which one is meant is not known.
async fn control_state(d: &mut impl Driver, name: &str, control: &Target) -> Result<Option<bool>, String> {
    let found = resolve(d, &control.including_hidden()).await.map_err(|e| format!("{name}: {e}"))?;
    let one = match found.as_slice() {
        [] => return Ok(None),
        [one] => one,
        _ => return Err(not_one(name, found.len())),
    };
    let value = page::call_value(d, one, CONTROL_STATE_JS, &[]).await.map_err(|e| format!("{name}: {e}"))?;
    value.as_bool().map(Some).ok_or_else(|| format!("the \"{name}\" control did not say whether it is on"))
}

fn not_one(name: &str, found: usize) -> String {
    format!("the \"{name}\" control matches {found} elements in the dialog, not one")
}

/// One control's state, while the dialog is open: it has to be there.
async fn control_is_on(d: &mut impl Driver, name: &str, control: &Target) -> Result<bool, String> {
    control_state(d, name, control).await?.ok_or_else(|| not_one(name, 0))
}

/// Each setting's value in the dialog right now, by name. The dialog is
/// opened and closed again; when reading fails after it opened, it is still
/// closed. A `read_closed` dialog is not opened: each control is read where
/// it is, and one that is not in the page is left out.
pub async fn read_preferences<D: Driver>(
    d: &mut D,
    prefs: &MenuPreferences,
    timing: &Timing,
) -> Result<BTreeMap<String, bool>, String> {
    if prefs.read_closed {
        document_ready(d, timing).await;
        let mut got = BTreeMap::new();
        for s in &prefs.settings {
            if let Some(on) = control_state(d, &s.name, &s.control).await? {
                got.insert(s.name.clone(), on);
            }
        }
        return Ok(got);
    }
    open_dialog(d, prefs, timing).await?;
    let mut got = BTreeMap::new();
    let mut failed = None;
    for s in &prefs.settings {
        match control_is_on(d, &s.name, &s.control).await {
            Ok(on) => {
                got.insert(s.name.clone(), on);
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    let closed = close_dialog(d, prefs, timing).await;
    if let Some(e) = failed {
        return Err(e);
    }
    closed?;
    Ok(got)
}

/// What a trip has set out to change of the account: each value as it was
/// found, noted before the click that changes it, so a click whose answer
/// never comes still counts.
#[derive(Debug, Clone, Default)]
pub(super) struct Touched {
    /// The side the account was switched from.
    pub(super) side: Option<String>,
    /// A side that was wanted while the page showed none.
    pub(super) unread: Option<String>,
    pub(super) settings: BTreeMap<String, bool>,
    /// How long the trip's switches of sides waited for the page's requests:
    /// not time a search for the area is charged with.
    pub(super) waited: Duration,
}

/// Make the account's preferences what the area needs (`wanted`, by name;
/// a setting it has no value for gets the recipe's `on`), changing only
/// those that differ. Answers a note for each one changed.
///
/// The change is a save (the page posts the new preferences), so a case
/// that must save nothing would have it stopped by the guard. The sign-in
/// is let through the guard for its own requests (`signin::sign_in_held`);
/// this takes the same allowance for the stretch that changes a setting and
/// lets the page reload, and gives it back after. A trip with nothing to
/// change never lets anything through.
///
/// A change reloads the page, by itself or once the dialog is closed: the
/// sign-in marker is waited for and `after_sign_in` run again, so the side
/// menu is opened the way the scripts expect. A dialog that will not close,
/// on a page that did not reload, is left behind by loading the home page.
///
/// A `read_closed` dialog is opened only when something has to change, and
/// a setting the area recorded no value for is left as the account has it
/// (`match_closed`).
pub async fn match_preferences<D: Driver>(
    d: &mut D,
    home: &Home,
    wanted: &BTreeMap<String, bool>,
    timing: &Timing,
) -> Result<Vec<String>, String> {
    match_preferences_noting(d, home, wanted, timing, &mut Touched::default()).await
}

/// `match_preferences` for a trip that puts back what it changed.
pub(super) async fn match_preferences_noting<D: Driver>(
    d: &mut D,
    home: &Home,
    wanted: &BTreeMap<String, bool>,
    timing: &Timing,
    touched: &mut Touched,
) -> Result<Vec<String>, String> {
    let Some(prefs) = &home.menu_preferences else { return Ok(Vec::new()) };
    if prefs.read_closed {
        return match_closed(d, home, prefs, wanted, timing, touched).await;
    }
    close_messages(d, home, &prefs.open.iter().collect::<Vec<_>>(), timing, "before a preference change").await;
    open_dialog(d, prefs, timing).await?;

    // What differs, read before anything is clicked.
    let mut differ = Vec::new();
    let mut failed = None;
    for s in &prefs.settings {
        let want = wanted.get(&s.name).copied().unwrap_or(s.on);
        match control_is_on(d, &s.name, &s.control).await {
            Ok(now) if now != want => differ.push((s, want)),
            Ok(_) => {}
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    if let Some(e) = failed {
        let _ = close_or_load_home(d, home, prefs, timing).await;
        return Err(e);
    }
    if differ.is_empty() {
        close_or_load_home(d, home, prefs, timing).await?;
        return Ok(Vec::new());
    }

    change_held(d, home, prefs, &differ, timing, touched).await
}

/// Close the dialog. One that will not close would sit over the menu: the
/// home page is loaded afresh, and the refusal is still the answer.
async fn close_or_load_home<D: Driver>(
    d: &mut D,
    home: &Home,
    prefs: &MenuPreferences,
    timing: &Timing,
) -> Result<(), String> {
    let closed = close_dialog(d, prefs, timing).await;
    if closed.is_err() {
        let loaded = load_home(d, home, timing).await;
        if !loaded.ok {
            crate::applog::warn(format!("menu preferences: {}", loaded.detail));
        }
    }
    closed
}

/// `match_preferences` for a dialog whose controls are read while it is
/// closed: nothing is clicked for an account that already matches, and
/// nothing is said where a control is not in the page.
async fn match_closed<D: Driver>(
    d: &mut D,
    home: &Home,
    prefs: &MenuPreferences,
    wanted: &BTreeMap<String, bool>,
    timing: &Timing,
    touched: &mut Touched,
) -> Result<Vec<String>, String> {
    let asked: Vec<_> = prefs.settings.iter().filter_map(|s| wanted.get(&s.name).map(|&want| (s, want))).collect();
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    document_ready(d, timing).await;
    let mut differ = Vec::new();
    for (s, want) in asked {
        if control_state(d, &s.name, &s.control).await?.is_some_and(|now| now != want) {
            differ.push((s, want));
        }
    }
    if differ.is_empty() {
        return Ok(Vec::new());
    }
    close_messages(d, home, &prefs.open.iter().collect::<Vec<_>>(), timing, "before a preference change").await;
    open_or_put_away(d, prefs, timing).await?;
    change_held(d, home, prefs, &differ, timing, touched).await
}

/// A listed pop-up over the page is closed before a click that changes the
/// account: one that covered the control would read as the control failing.
async fn close_messages<D: Driver>(d: &mut D, home: &Home, targets: &[&Target], timing: &Timing, before: &str) {
    let policy = Policy::only(home.origins.clone());
    super::popups::close_listed(d, &home.popups, targets, timing, &policy, before).await;
}

/// `open_dialog` that does not leave a half-opened one over the page.
async fn open_or_put_away<D: Driver>(d: &mut D, prefs: &MenuPreferences, timing: &Timing) -> Result<(), String> {
    for (i, target) in prefs.open.iter().enumerate() {
        let out = click(d, target, timing).await;
        if !out.ok {
            if i > 0 {
                put_away(d, prefs, timing).await;
            }
            return Err(format!("the preferences dialog would not open (click {}: {})", i + 1, out.detail));
        }
    }
    Ok(())
}

/// After a dialog opened only part of the way: close the dialog if it shows,
/// else click the first opener again, which puts its menu away. Best effort.
async fn put_away<D: Driver>(d: &mut D, prefs: &MenuPreferences, timing: &Timing) {
    if expect(d, &prefs.close, Check::Visible, 0, timing.poll_ms).await.ok {
        let _ = click(d, &prefs.close, timing).await;
    } else if let Some(first) = prefs.open.first() {
        let _ = click(d, first, timing).await;
    }
}

/// The change, the close and the reload are the app's own requests.
async fn change_held<D: Driver>(
    d: &mut D,
    home: &Home,
    prefs: &MenuPreferences,
    differ: &[(&super::recipe::MenuPreference, bool)],
    timing: &Timing,
    touched: &mut Touched,
) -> Result<Vec<String>, String> {
    d.hold_saves(true);
    let out = change_and_close(d, home, prefs, differ, timing, touched).await;
    d.hold_saves(false);
    out
}

/// Change each of `differ`, the dialog open on entry. A page that reloads
/// by itself on a change takes the dialog with it: it is opened again for the
/// next one, and nothing is closed after the last.
async fn change_and_close<D: Driver>(
    d: &mut D,
    home: &Home,
    prefs: &MenuPreferences,
    differ: &[(&super::recipe::MenuPreference, bool)],
    timing: &Timing,
    touched: &mut Touched,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let mut failed = None;
    let mut open = true;
    // A change the page has not reloaded for yet.
    let mut unloaded = false;
    for (s, want) in differ {
        if !open {
            document_ready(d, timing).await;
            open_or_put_away(d, prefs, timing).await?;
            open = true;
        }
        // Read again now the dialog is open: it may already be right.
        match control_is_on(d, &s.name, &s.control).await {
            Ok(now) if now == *want => continue,
            Ok(now) => {
                touched.settings.entry(s.name.clone()).or_insert(now);
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
        // Set before the click: a reload may follow it at once. A page that
        // will not take it says nothing about a reload, so none is read from
        // its absence: the dialog is closed as usual.
        let armed = page::eval_value(d, RELOAD_SENTINEL_SET_JS).await.is_ok();
        let out = click(d, &s.control, timing).await;
        if !out.ok {
            failed = Some(format!("the \"{}\" setting could not be changed ({})", s.name, out.detail));
            break;
        }
        notes.push(format!("{} turned {}", s.name, if *want { "on" } else { "off" }));
        if armed && reloads_by_itself(d, prefs, timing).await {
            open = false;
            unloaded = false;
            settle_after_reload(d, home, timing).await?;
        } else {
            unloaded = armed;
        }
    }

    if open {
        let closing = match notes.is_empty() {
            true => timing.clone(),
            false => Timing { action_ms: timing.action_ms.min(CLOSE_AFTER_CHANGE_MS), ..timing.clone() },
        };
        if let Err(e) = close_dialog(d, prefs, &closing).await {
            if !(unloaded && reloaded(d).await) {
                let loaded = load_home(d, home, timing).await;
                if !loaded.ok {
                    crate::applog::warn(format!("menu preferences: {}", loaded.detail));
                }
                return Err(failed.unwrap_or(e));
            }
        }
    }
    if let Some(e) = failed {
        return Err(e);
    }
    if unloaded {
        // The page reloads: wait for it to let go of the sentinel.
        let limit = Instant::now() + Duration::from_millis(timing.nav_ms.min(RELOAD_WAIT_MS));
        while Instant::now() < limit && !reloaded(d).await {
            d.idle(Duration::from_millis(timing.poll_ms)).await;
        }
        settle_after_reload(d, home, timing).await?;
    }
    Ok(notes)
}

/// Whether the document the sentinel was set on is gone. A look that fails
/// says nothing either way.
async fn reloaded(d: &mut impl Driver) -> bool {
    matches!(page::eval_value(d, RELOAD_SENTINEL_KEPT_JS).await, Ok(v) if v.as_bool() != Some(true))
}

/// After a change: whether the page reloads without the dialog being closed.
/// Waits until it does, or until its close control can be used and the grace
/// for a reload is over.
async fn reloads_by_itself<D: Driver>(d: &mut D, prefs: &MenuPreferences, timing: &Timing) -> bool {
    let began = Instant::now();
    let limit = Duration::from_millis(timing.nav_ms.min(RELOAD_WAIT_MS));
    let grace = Duration::from_millis(RELOAD_GRACE_MS).min(limit);
    loop {
        if reloaded(d).await {
            return true;
        }
        if began.elapsed() >= limit || (began.elapsed() >= grace && clickable_now(d, &prefs.close).await) {
            return false;
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// The new page: signed in, and the recipe's own steps run on it.
async fn settle_after_reload<D: Driver>(d: &mut D, home: &Home, timing: &Timing) -> Result<(), String> {
    let marker = expect(d, &home.signed_in, home.signed_in_check(), timing.nav_ms, timing.poll_ms).await;
    if !marker.ok {
        return Err("the page did not show it was signed in after the preferences were changed".to_string());
    }
    d.confirm_capture_site();
    if !home.after_sign_in.is_empty() {
        let policy = Policy::only(home.origins.clone());
        if let Err((n, why, _)) = signin::run_after_sign_in(d, &home.after_sign_in, &home.popups, timing, &policy).await {
            crate::applog::warn(format!("menu preferences: after_sign_in step {n} stopped: {why}"));
            return Err(format!("after_sign_in step {n} stopped after the preferences were changed"));
        }
    }
    Ok(())
}

/// How long a freshly loaded page may still show the old side before the
/// switch counts as refused.
const REFUSED_GRACE_MS: u64 = 2_000;

const SIDE_SENTINEL_SET_JS: &str = "window.__tcmSideSwitch = true";
const SIDE_SENTINEL_KEPT_JS: &str = "window.__tcmSideSwitch === true";

/// The longest a switch of sides waits for the page's requests, before the
/// click and again once the new side shows. The application keeps the side in
/// a cookie that every response writes again, so an answer still on its way
/// when the switch is clicked can put the old side back.
///
/// Before the click a request still in flight is waited for until it is this
/// old, so one slow answer is covered to the whole cap. After the switch it
/// counts only to `LONG_LIVED` (10 s), so that a page with a stream that never
/// ends does not cost the whole cap twice on every switch. Neither wait counts
/// a request the page repeats to the same path (`net_record::POLL_REPEAT`).
pub const SIDE_SETTLE_CAP: Duration = Duration::from_secs(20);

/// `SIDE_SETTLE_CAP`, and never longer than a page is given to load.
pub fn side_settle_cap(timing: &Timing) -> Duration {
    SIDE_SETTLE_CAP.min(Duration::from_millis(timing.nav_ms))
}

/// Which side of a switch a wait is on.
#[derive(Clone, Copy, PartialEq)]
enum Around {
    Before,
    After,
}

/// Let the page's requests end around a switch of sides (`SIDE_SETTLE_CAP`),
/// through any dialog the page opens meanwhile. Never a failure: a page still
/// busy at the end of the time, or a request still in flight before the
/// click, is said in the log and the trip goes on. A Stop ends the wait.
async fn settle_side<D: Driver>(
    d: &mut D,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    around: Around,
    touched: &mut Touched,
) {
    let cap = side_settle_cap(timing);
    let long_lived = if around == Around::Before { cap } else { LONG_LIVED };
    let wanted = SettleFor { longest: cap, long_lived, past_dialogs: true, stop: cancel };
    let (ended, waited) = settle_within(d, timing, wanted).await;
    touched.waited += waited;
    // A request can grow too old to count while still unanswered. Asked with
    // the time waited added, it is one this wait was counting.
    let unanswered = around == Around::Before
        && ended != Settled::Stopped
        && d.net_quiet_for(long_lived + waited).is_some_and(|q| q.in_flight > 0);
    let what = match (ended, unanswered) {
        (Settled::Capped, _) => "the page's requests had not settled",
        (_, true) => "a request was still unanswered",
        _ => return,
    };
    let when = if around == Around::Before { "before" } else { "after" };
    crate::applog::info(format!("Auto Test: {what} after {} s, {when} the switch of sides; it goes on", waited.as_secs()));
}

/// Why a switch of sides did not happen.
#[derive(Debug, Clone, PartialEq)]
pub enum ModeError {
    /// The page loaded again, ready, and still showed the side it was on:
    /// this account may not use the other.
    Refused { to: String },
    Failed(String),
}

impl std::fmt::Display for ModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModeError::Refused { to } => write!(f, "the application did not let this account switch to {to} mode"),
            ModeError::Failed(why) => f.write_str(why),
        }
    }
}

/// The longest `read_mode` looks for a mode's marker.
const MODE_LOOK_MS: u64 = 2_000;

/// The mode the account is in right now: the name of the recipe's mode whose
/// `shown` is visible, looked for up to `expect_ms` (at most two seconds). `None`
/// when no mode shows, which is an account that has only one.
pub async fn read_mode<D: Driver>(d: &mut D, modes: &[MenuMode], timing: &Timing) -> Option<String> {
    if modes.is_empty() {
        return None;
    }
    let limit = Instant::now() + Duration::from_millis(timing.expect_ms.min(MODE_LOOK_MS));
    loop {
        for m in modes {
            if expect(d, &m.shown, Check::Visible, 0, timing.poll_ms).await.ok {
                return Some(m.name.clone());
            }
        }
        if Instant::now() >= limit {
            return None;
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// Put the account in `wanted` mode (the area's), when the recipe names modes
/// and the account shows one it is not in. Answers a note when it switched.
/// Nothing is done for an area that recorded no mode, a recipe without modes,
/// or an account that shows none (it has only one mode).
pub async fn match_mode<D: Driver>(
    d: &mut D,
    home: &Home,
    wanted: Option<&str>,
    timing: &Timing,
) -> Result<Option<String>, ModeError> {
    match_mode_noting(d, home, wanted, timing, None, &mut Touched::default()).await
}

/// `match_mode` for a trip that puts back what it changed.
pub(super) async fn match_mode_noting<D: Driver>(
    d: &mut D,
    home: &Home,
    wanted: Option<&str>,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    touched: &mut Touched,
) -> Result<Option<String>, ModeError> {
    let Some(w) = wanted else { return Ok(None) };
    if home.modes.is_empty() {
        return Ok(None);
    }
    let Some(target) = home.modes.iter().find(|m| m.name.eq_ignore_ascii_case(w)) else {
        // Modes the saved recipe never named are not held against an area.
        if home.modes.iter().all(|m| m.built_in) {
            return Ok(None);
        }
        return Err(ModeError::Failed(format!("the area's mode {w} is not one the recipe names")));
    };
    let Some(from) = read_mode(d, &home.modes, timing).await else {
        touched.unread = Some(target.name.clone());
        return Ok(None);
    };
    if from.eq_ignore_ascii_case(&target.name) {
        return Ok(None);
    }
    // The switch may save the mode on the server, so a case that must save
    // nothing would have it stopped by the guard: the click and the wait for
    // the new mode are the app's own requests, held for exactly that stretch
    // and given back on every way out.
    touched.side.get_or_insert_with(|| from.clone());
    // An answer still on its way can put the old side back (`SIDE_SETTLE_CAP`).
    // Waited for outside the hold: what the page saves meanwhile is its own.
    // The pop-ups are closed afterwards, so a late error box is closed too.
    settle_side(d, timing, cancel, Around::Before, touched).await;
    close_messages(d, home, &[&target.switch], timing, "before a side switch").await;
    d.hold_saves(true);
    let switched = switch_and_wait(d, home, target, &from, timing).await;
    d.hold_saves(false);
    switched?;
    // And the new side's page is left alone until its requests have ended, so
    // that nothing navigates over one. Also outside the hold: the switch is
    // made once the new side shows, and a case that must save nothing has what
    // that page then sends stopped, as anywhere else.
    settle_side(d, timing, cancel, Around::After, touched).await;
    Ok(Some(format!("switched from {from} to {} mode", target.name)))
}

async fn switch_and_wait<D: Driver>(
    d: &mut D,
    home: &Home,
    target: &MenuMode,
    from: &str,
    timing: &Timing,
) -> Result<(), ModeError> {
    let armed = page::eval_value(d, SIDE_SENTINEL_SET_JS).await.is_ok();
    let out = click(d, &target.switch, timing).await;
    if !out.ok {
        let why = format!("could not switch from {from} to {} mode ({})", target.name, out.detail);
        return Err(ModeError::Failed(why));
    }
    // An account that may not use a side is sent back: the page loads again,
    // ready, and still shows the side it was on. After a short grace that is
    // the answer, not something to wait out.
    let was = home.modes.iter().find(|m| m.name.eq_ignore_ascii_case(from)).filter(|_| armed);
    let limit = Instant::now() + Duration::from_millis(timing.nav_ms);
    let mut back_since = None;
    loop {
        let shown = expect(d, &target.shown, Check::Visible, 0, timing.poll_ms).await;
        if shown.ok {
            return Ok(());
        }
        // A browser that stopped answering is not waited on.
        if shown.harness && super::nav::dead(d).await {
            return Err(ModeError::Failed(format!("the browser did not answer while switching to {} mode", target.name)));
        }
        let back = match was {
            Some(was) => {
                let loaded = matches!(page::eval_value(d, SIDE_SENTINEL_KEPT_JS).await, Ok(v) if v.as_bool() != Some(true));
                loaded
                    && expect(d, &home.signed_in, home.signed_in_check(), 0, timing.poll_ms).await.ok
                    && expect(d, &was.shown, Check::Visible, 0, timing.poll_ms).await.ok
            }
            None => false,
        };
        if !back {
            back_since = None;
        } else if back_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(REFUSED_GRACE_MS) {
            return Err(ModeError::Refused { to: target.name.clone() });
        }
        if Instant::now() >= limit {
            return Err(ModeError::Failed(format!("the page did not show {} mode after switching from {from}", target.name)));
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}
