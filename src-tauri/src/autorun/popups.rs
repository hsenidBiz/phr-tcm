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
use super::runner::ended_by_stop;
use super::recipe::{ClosePopup, SignInRecipe};
use crate::browser::actions::{execute_in, shown_now, Action, ActionOutcome, Policy};
use crate::browser::cdp::Driver;
use crate::browser::locator::{resolve, LocatorStep, Target};
use crate::browser::page;
use crate::browser::timing::Timing;
use std::sync::Mutex;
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
/// The least a close click is given, however little of the limit is left.
const MIN_CLICK_MS: u64 = 100;

/// `this` is an element, the arguments the message boxes showing now: is it
/// one of them, or inside one?
pub const INSIDE_JS: &str = r#"function(...boxes) {
  for (let n = this; n; n = n.parentNode || n.host) if (boxes.includes(n)) return true;
  return false;
}"#;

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

/// Is one of `targets` the pop-up or inside it, as the page stands? For a
/// target written another way than the pop-up (`aimed_at` reads the locators
/// alone). One element of several matches inside is enough.
async fn inside<D: Driver>(d: &mut D, targets: &[&Target], p: &ClosePopup) -> bool {
    if targets.is_empty() {
        return false;
    }
    // Both sets of handles are used together: nothing is released between.
    page::release(d).await;
    let boxes = resolve(d, &p.shown).await.unwrap_or_default();
    let mut found = false;
    if !boxes.is_empty() {
        'targets: for t in targets {
            for h in resolve(d, t).await.unwrap_or_default() {
                let answer = page::call_value_with_handles(d, &h, INSIDE_JS, &boxes).await;
                if answer.is_ok_and(|v| v.as_bool() == Some(true)) {
                    found = true;
                    break 'targets;
                }
            }
        }
    }
    page::release(d).await;
    found
}

/// Is an action on `targets` an action on the pop-up `p`?
async fn on_message<D: Driver>(d: &mut D, targets: &[&Target], p: &ClosePopup) -> bool {
    aimed_at(targets, p) || inside(d, targets, p).await
}

/// The messages of `up` that a click on `targets` is on: only those can be
/// gone because of it.
pub async fn only_on<D: Driver>(
    d: &mut D,
    targets: &[&Target],
    up: Vec<(ClosePopup, Option<i64>)>,
) -> Vec<(ClosePopup, Option<i64>)> {
    let mut kept = Vec::new();
    for (p, id) in up {
        if on_message(d, targets, &p).await {
            kept.push((p, id));
        }
    }
    kept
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
        // Each click gets what is left of the one limit, never a new one.
        let left = limit.saturating_sub(began.elapsed()).as_millis() as u64;
        let rest = Timing { action_ms: left.max(MIN_CLICK_MS), ..timing.clone() };
        let out = close_one(d, p, &rest, policy).await;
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
async fn close_up<D: Driver>(
    d: &mut D,
    p: &ClosePopup,
    timing: &Timing,
    policy: &Policy,
    before: &str,
    known: &[Stuck],
) -> (u32, Vec<String>) {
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
        if !up(d, p).await || stays(d, p, known).await {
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

/// Whether a note says a pop-up is still there: said on a trip's or a
/// sign-in's outcome, where a close that worked is not.
pub fn is_close_failure(note: &str) -> bool {
    note.contains(" was showing and could not be closed: ") || note.contains(" was still showing after it was closed ")
}

/// What `close_listed` did.
#[derive(Debug, Default)]
pub struct Closed {
    /// What to say, in order; none when nothing was up.
    pub notes: Vec<String>,
    /// How many were really closed.
    pub count: u32,
    /// Those still there.
    pub stuck: Vec<Stuck>,
}

/// A message that would not close: the recipe's name for it, and the node
/// number of the close control that was on top. Only that one is left alone:
/// another of the same name over it is still closed.
pub type Stuck = (String, Option<i64>);

/// Is the message on top of `p` now one `known` to stay?
async fn stays<D: Driver>(d: &mut D, p: &ClosePopup, known: &[Stuck]) -> bool {
    let name = p.name.trim();
    if !known.iter().any(|(n, _)| n == name) {
        return false;
    }
    let top = close_controls(d, p).await.last().copied();
    known.iter().any(|(n, id)| n == name && *id == top)
}

impl Closed {
    /// The notes about what is still there, added to `said` once each.
    pub fn failures_into(&self, said: &mut Vec<String>) {
        for n in self.notes.iter().filter(|n| is_close_failure(n)) {
            if !said.contains(n) {
                said.push(n.clone());
            }
        }
    }
}

/// Each listed pop-up that is up right now is closed, except one that
/// `targets` aim at or into. A look the browser does not answer reads as not
/// up, and nothing more than the looks is done when none is.
pub async fn close_listed<D: Driver>(
    d: &mut D,
    popups: &[ClosePopup],
    targets: &[&Target],
    timing: &Timing,
    policy: &Policy,
    before: &str,
) -> Closed {
    close_but(d, popups, targets, timing, policy, before, &[]).await
}

/// `close_listed`, leaving alone each message `known` to stay.
pub async fn close_but<D: Driver>(
    d: &mut D,
    popups: &[ClosePopup],
    targets: &[&Target],
    timing: &Timing,
    policy: &Policy,
    before: &str,
    known: &[Stuck],
) -> Closed {
    let mut closed = Closed::default();
    for p in popups {
        if aimed_at(targets, p) || !up(d, p).await {
            continue;
        }
        // Only the application's error message is left alone once it would
        // not close, or for a target inside it: an ordinary pop-up is tried
        // again before every action, as its `shown` may be as wide as the page.
        if p.error && (stays(d, p, known).await || inside(d, targets, p).await) {
            continue;
        }
        let (count, notes) = close_up(d, p, timing, policy, before, known).await;
        if p.error && notes.iter().any(|n| is_close_failure(n)) {
            let top = close_controls(d, p).await.last().copied();
            closed.stuck.push((p.name.trim().to_string(), top));
        }
        closed.count += count;
        closed.notes.extend(notes);
    }
    closed
}

/// Before `action`: `close_listed`, when the action is one a pop-up could be
/// in the way of. A pop-up the action itself aims at is left to the action
/// (a script's own guard on the banner's x still works). A message in
/// `stuck` would not close earlier in the step and is left alone; one that
/// will not close now is added to it.
pub async fn close_shown<D: Driver>(
    d: &mut D,
    popups: &[ClosePopup],
    action: &Action,
    timing: &Timing,
    policy: &Policy,
    stuck: &Mutex<Vec<Stuck>>,
) -> Vec<String> {
    if popups.is_empty() || !touches_the_page(action) {
        return Vec::new();
    }
    let known = stuck.lock().map(|s| s.clone()).unwrap_or_default();
    let before = format!("before {}", action.kind());
    let closed = close_but(d, popups, &action.targets(), timing, policy, &before, &known).await;
    if let Ok(mut s) = stuck.lock() {
        s.extend(closed.stuck);
    }
    closed.notes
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
    // A stopped outcome keeps its words: a replay reads them exactly.
    if !notes.is_empty() && !ended_by_stop(out) {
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
            closed += close_up(d, p, timing, &policy, "before the discovery's first look", &[]).await.0 as usize;
        }
        // An error message is not expected, so it is not waited for.
        if popups.iter().zip(&done).all(|(p, done)| p.error || *done) || std::time::Instant::now() >= deadline {
            break;
        }
        d.idle(std::time::Duration::from_millis(timing.poll_ms.max(1))).await;
    }
    closed
}
