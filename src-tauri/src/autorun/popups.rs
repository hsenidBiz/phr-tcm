//! The project's known pop-ups (`SignInRecipe::close_when_shown`), closed
//! by the runner right before an action that touches the page, before each
//! click of a trip to an area, and after a sign-in's `after_sign_in`.
//!
//! One look per pop-up, no waiting when none is up: one that is up has its
//! close control clicked, and the action then runs as written. The action's
//! outcome says so ("closed the cookie banner first"), and says so too when
//! the close did not work - the action then fails, if it fails, the way it
//! always would have ("is covered by div#cookieBanner..."). A pop-up is
//! tried once, never twice. The application's own error message (`error`) is
//! the exception: it is closed until none is left, at most `MAX_ERRORS`
//! times at one place, and each one that is really gone is counted for the
//! case (`closed_errors`). Nothing not on the list is ever closed.
//!
//! Called from the runner's one place for a plain action (`runner::plain`),
//! which every unattended run, watched run, try, discovery and replay goes
//! through, so what an assistant sees while writing a script is what a run
//! does.

use super::closed_errors;
use super::recipe::{ClosePopup, SignInRecipe};
use crate::browser::actions::{execute_in, shown_now, Action, ActionOutcome, Policy};
use crate::browser::cdp::Driver;
use crate::browser::locator::{resolve, LocatorStep, Target};
use crate::browser::page;
use crate::browser::timing::Timing;
use std::time::Duration;
use tokio::time::Instant;

/// The longest the close click waits for its control to be usable. The
/// control belongs to a pop-up that was just seen up, so it is there at
/// once or not at all; this only bounds a slow page.
pub const CLOSE_MS: u64 = 2_000;
/// The most error messages closed at one place: one that keeps coming back
/// is left, and said.
pub const MAX_ERRORS: u32 = 5;
/// How long an error message is watched before its close is clicked again:
/// a click while it was still fading in is ignored.
const RECLICK_MS: u64 = 250;

/// Whether `action` acts on an element a pop-up could sit over. Checks,
/// waits, navigation and tab actions look or go elsewhere; a key press goes
/// to whatever has focus, which clicking a close control would move.
pub fn touches_the_page(action: &Action) -> bool {
    matches!(
        action,
        Action::Click { .. } | Action::Hover { .. } | Action::Scroll { .. } | Action::ExpectNoChange { .. } | Action::Fill { .. } | Action::SelectOption { .. } | Action::Drag { .. } | Action::Upload { .. }
    )
}

/// Said on an action after the runner closed `name` before it.
pub fn closed(name: &str) -> String {
    format!("closed the {name} first")
}

/// Said on an action after the runner closed `n` messages called `name`.
fn closed_times(name: &str, n: u32) -> String {
    if n == 1 {
        closed(name)
    } else {
        format!("closed the {name} {n} times first")
    }
}

/// Said when an error message was still there after `MAX_ERRORS` closes.
pub fn left(name: &str) -> String {
    format!("the {name} was still showing after it was closed {MAX_ERRORS} times")
}

/// Said on an action when `name` was up and clicking its close control
/// did not work.
pub fn not_closed(name: &str, why: &str) -> String {
    format!("the {name} was showing and could not be closed: {why}")
}

/// What closes `p` right now. The application's error message can be up more
/// than once, one over another: the last of them in the page is on top, so
/// that one's control is taken.
async fn close_target<D: Driver>(d: &mut D, p: &ClosePopup) -> Target {
    if p.error {
        let found = resolve(d, &p.close).await.map_or(0, |f| f.len());
        let mut links = p.close.links();
        if let Some(last) = links.last_mut().filter(|l| l.nth.is_none() && found > 1) {
            last.nth = i32::try_from(found - 1).ok();
            return Target::Chain(links);
        }
    }
    p.close.clone()
}

/// Click `p`'s close control once.
async fn close_one<D: Driver>(d: &mut D, p: &ClosePopup, timing: &Timing, policy: &Policy) -> ActionOutcome {
    let short = Timing { action_ms: timing.action_ms.min(CLOSE_MS), ..timing.clone() };
    let selector = close_target(d, p).await;
    execute_in(d, &Action::Click { selector }, &short, &policy.as_runner()).await
}

/// Whether `target`'s link `t` names the same element as the message's `m`:
/// the same step, the step without the message's `has_text` (a wider locator
/// for it), or CSS that goes on into it.
fn names(t: &LocatorStep, m: &LocatorStep) -> bool {
    if t == m || *t == (LocatorStep { has_text: None, ..m.clone() }) {
        return true;
    }
    match (&t.css, &m.css) {
        (Some(t), Some(m)) => t.strip_prefix(m.as_str()).is_some_and(|rest| rest.starts_with([' ', '>'])),
        _ => false,
    }
}

/// Is one of `targets` the pop-up, its close control, or something inside
/// either? Read from the locators alone: a target written another way (by
/// role and name from the top of the page, say) is not seen to be inside.
pub fn aimed_at(targets: &[&Target], p: &ClosePopup) -> bool {
    let shown = p.shown.links();
    let close = p.close.links();
    targets.iter().any(|t| {
        let t = t.links();
        [&shown, &close].iter().any(|msg| t.len() >= msg.len() && msg.iter().zip(&t).all(|(m, t)| names(t, m)))
    })
}

async fn up<D: Driver>(d: &mut D, p: &ClosePopup) -> bool {
    matches!(shown_now(d, &p.shown).await, Ok(Some(true)))
}

/// The close controls showing now, as the browser's own node numbers, in
/// page order. A control whose number cannot be read is left out.
async fn close_controls<D: Driver>(d: &mut D, p: &ClosePopup) -> Vec<i64> {
    page::release(d).await;
    let mut ids = Vec::new();
    for h in resolve(d, &p.close).await.unwrap_or_default() {
        ids.extend(page::backend_id(d, &h).await.ok());
    }
    ids
}

/// Is the message whose close control is `id` gone? Another may be up under
/// it, or have come meanwhile. A look that does not answer says nothing.
async fn gone<D: Driver>(d: &mut D, p: &ClosePopup, id: Option<i64>) -> bool {
    match shown_now(d, &p.shown).await {
        Ok(Some(false)) => true,
        Ok(Some(true)) => match id {
            Some(id) => !close_controls(d, p).await.contains(&id),
            None => false,
        },
        _ => false,
    }
}

/// Close the topmost error message: clicked, and looked for, and clicked
/// again while it stays, up to the close's own limit. `Err` is why it is
/// still there.
async fn close_message<D: Driver>(d: &mut D, p: &ClosePopup, timing: &Timing, policy: &Policy) -> Result<(), String> {
    let id = close_controls(d, p).await.last().copied();
    let limit = Duration::from_millis(timing.action_ms.min(CLOSE_MS));
    let again = Duration::from_millis(RECLICK_MS).min(limit / 3);
    let poll = Duration::from_millis(timing.poll_ms.max(1));
    let began = Instant::now();
    loop {
        let out = close_one(d, p, timing, policy).await;
        let clicked = Instant::now();
        loop {
            d.idle(poll).await;
            if gone(d, p, id).await {
                return Ok(());
            }
            if clicked.elapsed() >= again || began.elapsed() >= limit {
                break;
            }
        }
        if began.elapsed() >= limit {
            return Err(if out.ok { "it stayed after its close was clicked".to_string() } else { out.detail });
        }
    }
}

/// Close `p`, which was just seen up, and say what happened: nothing to say
/// is never the answer. `before` ends the log line ("before click").
async fn close_up<D: Driver>(d: &mut D, p: &ClosePopup, timing: &Timing, policy: &Policy, before: &str) -> (u32, Vec<String>) {
    let name = p.name.trim();
    let refused = |why: &str| {
        crate::applog::warn(format!("Auto Test: the {name} was showing and could not be closed: {why}"));
        not_closed(name, why)
    };
    if !p.error {
        let out = close_one(d, p, timing, policy).await;
        if !out.ok {
            return (0, vec![refused(&out.detail)]);
        }
        crate::applog::info(format!("Auto Test: closed the {name} {before}"));
        return (1, vec![closed(name)]);
    }
    let mut count = 0;
    let mut wrong = None;
    loop {
        if count == MAX_ERRORS {
            crate::applog::warn(format!("Auto Test: {}", left(name)));
            wrong = Some(left(name));
            break;
        }
        if let Err(why) = close_message(d, p, timing, policy).await {
            wrong = Some(refused(&why));
            break;
        }
        count += 1;
        closed_errors::note(name);
        crate::applog::info(format!("Auto Test: closed the {name} {before}"));
        if !up(d, p).await {
            break;
        }
    }
    let mut notes = Vec::new();
    if count > 0 {
        notes.push(closed_times(name, count));
    }
    notes.extend(wrong);
    (count, notes)
}

/// Each listed pop-up that is up right now is closed, except one that
/// `targets` aim at or into. The notes to say, in order - none when nothing
/// was up. A look the browser does not answer reads as not up.
pub async fn close_listed<D: Driver>(
    d: &mut D,
    popups: &[ClosePopup],
    targets: &[&Target],
    timing: &Timing,
    policy: &Policy,
    before: &str,
) -> Vec<String> {
    let mut notes = Vec::new();
    for p in popups {
        if aimed_at(targets, p) || !up(d, p).await {
            continue;
        }
        notes.extend(close_up(d, p, timing, policy, before).await.1);
    }
    notes
}

/// Before `action`: `close_listed`, when the action is one a pop-up could be
/// in the way of. A pop-up the action itself aims at is left to the action
/// (a script's own guard on the banner's x still works).
pub async fn close_shown<D: Driver>(
    d: &mut D,
    popups: &[ClosePopup],
    action: &Action,
    timing: &Timing,
    policy: &Policy,
) -> Vec<String> {
    if popups.is_empty() || !touches_the_page(action) {
        return Vec::new();
    }
    close_listed(d, popups, &action.targets(), timing, policy, &format!("before {}", action.kind())).await
}

/// The listed error messages up now, each with the node number of its
/// topmost close control: what `count_gone` compares with after something
/// that is not this module may have closed one.
pub async fn errors_up<D: Driver>(d: &mut D, popups: &[ClosePopup]) -> Vec<(ClosePopup, Option<i64>)> {
    let mut found = Vec::new();
    for p in popups.iter().filter(|p| p.error) {
        if up(d, p).await {
            found.push((p.clone(), close_controls(d, p).await.last().copied()));
        }
    }
    found
}

/// Count each message of `before` that has gone since, waiting for one that
/// is still fading out as long as a close is waited for.
pub async fn count_gone<D: Driver>(d: &mut D, before: Vec<(ClosePopup, Option<i64>)>, timing: &Timing) {
    for (p, id) in before {
        let limit = Duration::from_millis(timing.action_ms.min(CLOSE_MS));
        let began = Instant::now();
        loop {
            if gone(d, &p, id).await {
                closed_errors::note(p.name.trim());
                crate::applog::info(format!("Auto Test: the sign-in's own step closed the {}", p.name.trim()));
                break;
            }
            if began.elapsed() >= limit {
                break;
            }
            d.idle(Duration::from_millis(timing.poll_ms.max(1))).await;
        }
    }
}

/// `notes` added to `out`, in brackets after what it says.
pub fn add_notes(out: &mut ActionOutcome, notes: &[String]) {
    if !notes.is_empty() {
        out.detail.push_str(&format!(" ({})", notes.join("; ")));
    }
}

/// Right after a discovery lands: each of the recipe's pop-ups that is up -
/// or comes up within `within_ms`, since a banner often appears a moment
/// after the page - has its close control clicked, so the first action is
/// never covered. Looks at the timing's `poll_ms` rhythm; one look at least,
/// so `0` is a single look. Only a listed `close` selector is ever clicked,
/// each pop-up tried at most once (an error message until none is left, as
/// `close_listed`). How many it closed. Returns early once every
/// listed pop-up that is not an error message has been closed.
pub async fn close_shown_within<D: Driver>(d: &mut D, recipe: &SignInRecipe, within_ms: u64, timing: &Timing) -> usize {
    let popups = &recipe.close_when_shown;
    if popups.is_empty() {
        return 0;
    }
    let policy = Policy::only(recipe.origins());
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(within_ms);
    let mut done = vec![false; popups.len()];
    let mut closed = 0;
    loop {
        for (i, p) in popups.iter().enumerate() {
            if done[i] || !matches!(shown_now(d, &p.shown).await, Ok(Some(true))) {
                continue;
            }
            // Tried once either way: a close that did not work is not retried.
            done[i] = true;
            closed += close_up(d, p, timing, &policy, "before the discovery's first look").await.0 as usize;
        }
        // An error message is not expected, so it is not waited for.
        if popups.iter().zip(&done).all(|(p, done)| p.error || *done) || std::time::Instant::now() >= deadline {
            break;
        }
        d.idle(std::time::Duration::from_millis(timing.poll_ms.max(1))).await;
    }
    closed
}
