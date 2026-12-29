//! The application's menu preferences, set by the app itself after a
//! sign-in. An area is recorded with its menu drawn one way (grouped, say,
//! or flat); an account signed in with the other draws a different menu, and
//! the area's clicks find nothing. The project's recipe names the dialog
//! (`MenuPreferences`) and the area keeps the values in force when it was
//! saved (`ModulePath::preferences`); here the dialog is read and, only
//! where an account differs, changed.

use super::nav::Home;
use super::recipe::{MenuMode, MenuPreferences};
use super::signin;
use crate::browser::actions::{execute_in, Action, ActionOutcome, Policy};
use crate::browser::cdp::Driver;
use crate::browser::expect::{expect, Check};
use crate::browser::locator::{resolve, Target};
use crate::browser::page;
use crate::browser::timing::Timing;
use std::collections::BTreeMap;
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
/// A change reloads the page: the sign-in marker is waited for and
/// `after_sign_in` run again, so the side menu is opened the way the
/// scripts expect.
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
    let Some(prefs) = &home.menu_preferences else { return Ok(Vec::new()) };
    if prefs.read_closed {
        return match_closed(d, home, prefs, wanted, timing).await;
    }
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
        let _ = close_dialog(d, prefs, timing).await;
        return Err(e);
    }
    if differ.is_empty() {
        close_dialog(d, prefs, timing).await?;
        return Ok(Vec::new());
    }

    change_held(d, home, prefs, &differ, timing).await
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
) -> Result<Vec<String>, String> {
    let mut differ = Vec::new();
    for s in &prefs.settings {
        let Some(&want) = wanted.get(&s.name) else { continue };
        if control_state(d, &s.name, &s.control).await?.is_some_and(|now| now != want) {
            differ.push((s, want));
        }
    }
    if differ.is_empty() {
        return Ok(Vec::new());
    }
    for (i, target) in prefs.open.iter().enumerate() {
        let out = click(d, target, timing).await;
        if !out.ok {
            if i > 0 {
                put_away(d, prefs, timing).await;
            }
            return Err(format!("the preferences dialog would not open (click {}: {})", i + 1, out.detail));
        }
    }
    change_held(d, home, prefs, &differ, timing).await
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
) -> Result<Vec<String>, String> {
    d.hold_saves(true);
    let out = change_and_close(d, home, prefs, differ, timing).await;
    d.hold_saves(false);
    out
}

async fn change_and_close<D: Driver>(
    d: &mut D,
    home: &Home,
    prefs: &MenuPreferences,
    differ: &[(&super::recipe::MenuPreference, bool)],
    timing: &Timing,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let mut failed = None;
    for (s, want) in differ {
        let out = click(d, &s.control, timing).await;
        if !out.ok {
            failed = Some(format!("the \"{}\" setting could not be changed ({})", s.name, out.detail));
            break;
        }
        notes.push(format!("{} turned {}", s.name, if *want { "on" } else { "off" }));
    }
    let _ = page::eval_value(d, RELOAD_SENTINEL_SET_JS).await;
    let closed = close_dialog(d, prefs, timing).await;
    if let Some(e) = failed {
        return Err(e);
    }

    // The page reloads: wait for it to let go of the sentinel, then for the
    // signed-in page and the recipe's own steps.
    let limit = Instant::now() + Duration::from_millis(timing.nav_ms.min(RELOAD_WAIT_MS));
    while Instant::now() < limit {
        match page::eval_value(d, RELOAD_SENTINEL_KEPT_JS).await {
            Ok(v) if v.as_bool() == Some(true) => d.idle(Duration::from_millis(timing.poll_ms)).await,
            _ => break,
        }
    }
    let marker = expect(d, &home.signed_in, home.signed_in_check(), timing.nav_ms, timing.poll_ms).await;
    if !marker.ok {
        return Err("the page did not show it was signed in after the preferences were changed".to_string());
    }
    d.confirm_capture_site();
    if !home.after_sign_in.is_empty() {
        let policy = Policy::only(home.origins.clone());
        if let Err((n, why, _)) = signin::run_after_sign_in(d, &home.after_sign_in, timing, &policy).await {
            crate::applog::warn(format!("menu preferences: after_sign_in step {n} stopped: {why}"));
            return Err(format!("after_sign_in step {n} stopped after the preferences were changed"));
        }
    }
    closed?;
    Ok(notes)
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
) -> Result<Option<String>, String> {
    let Some(w) = wanted else { return Ok(None) };
    if home.modes.is_empty() {
        return Ok(None);
    }
    let Some(target) = home.modes.iter().find(|m| m.name.eq_ignore_ascii_case(w)) else {
        return Err(format!("the area's mode {w} is not one the recipe names"));
    };
    let Some(from) = read_mode(d, &home.modes, timing).await else { return Ok(None) };
    if from.eq_ignore_ascii_case(&target.name) {
        return Ok(None);
    }
    // The switch may save the mode on the server, so a case that must save
    // nothing would have it stopped by the guard: the click and the wait for
    // the new mode are the app's own requests, held for exactly that stretch
    // and given back on every way out.
    d.hold_saves(true);
    let switched = switch_and_wait(d, target, &from, timing).await;
    d.hold_saves(false);
    switched?;
    Ok(Some(format!("switched from {from} to {} mode", target.name)))
}

async fn switch_and_wait<D: Driver>(
    d: &mut D,
    target: &super::recipe::MenuMode,
    from: &str,
    timing: &Timing,
) -> Result<(), String> {
    let out = click(d, &target.switch, timing).await;
    if !out.ok {
        return Err(format!("could not switch from {from} to {} mode ({})", target.name, out.detail));
    }
    let shown = expect(d, &target.shown, Check::Visible, timing.nav_ms, timing.poll_ms).await;
    if !shown.ok {
        return Err(format!("the page did not show {} mode after switching from {from}", target.name));
    }
    Ok(())
}
