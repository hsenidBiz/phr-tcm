//! What the page showed during a step, even when it is gone by the time a
//! check looks: a toast that faded, a banner that was replaced.
//!
//! The runner arms one observer when a step that holds `expect_text_seen` or
//! `expect_no_message` begins (`step_observer.js`: a `MutationObserver` on
//! the page and on every same-origin frame of it), and reads it after each
//! action, merging what it finds into the step's `Seen`. An action that
//! loads a new document takes the observer with it, so the record is read
//! before the document goes where the runner can tell, and the observer is
//! armed again on the new one after every read.
//!
//! Secrecy is the rule everything here bends to. The observer records text
//! the page shows and nothing else: it never reads an `input`, `textarea` or
//! `select` value, and nothing inside a password field or a `contenteditable`
//! region. What it records is held in the step's `Seen` and is shown only by
//! a check that names it: `expect_text_seen` says the text it was asked for,
//! `expect_no_message` says the one message it found (redacted).
//!
//! The observer never fails a step on its own. An arm or a read that fails
//! (a page that is navigating, a closed tab) is logged and reads as nothing
//! seen.
//!
//! Discovery's page reads (`page_messages`) never arm it: only a run or a try
//! (`runner::run_step_in_run`) does.

use super::actions::{Action, ActionOutcome};
use super::cdp::Driver;
use super::expect::{self, Check};
use super::locator::Target;
use super::page;
use super::page_messages::{new_messages, read_page_messages, PageMessage};
use super::timing::Timing;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The most texts, and the most messages, one step keeps.
pub const MAX_SEEN: usize = 500;
/// The longest one kept text is, in characters.
pub const MAX_SEEN_CHARS: usize = 300;
/// How long `expect_no_message` keeps watching after the step's last action
/// when it names no `within_ms`.
pub const NO_MESSAGE_MS: u32 = 1_500;
/// The longest `expect_no_message` may be asked to watch.
pub const MAX_NO_MESSAGE_MS: u32 = 10_000;
/// A message shown in a failure is cut to this many characters.
pub const MAX_SHOWN_CHARS: usize = 300;

/// Installs the observer on the page and its same-origin frames, once each
/// (a window that has one keeps it). Evaluates to `true`. The same text is
/// seeded into every new document of a watched step, where it also flushes
/// the record to `BINDING` when the document goes.
pub const OBSERVER_JS: &str = concat!(
    "(() => {\nconst DRAIN = false;\nconst STOP = false;\n",
    include_str!("message_rules.js"),
    include_str!("step_observer.js"),
    "\n})()"
);

/// Hands over what every observer has recorded, and clears it:
/// `{ texts, messages, truncated }`. The message rule is
/// `page_messages`' own (`message_rules.js`).
pub const READ_JS: &str = concat!(
    "(() => {\nconst DRAIN = true;\nconst STOP = false;\n",
    include_str!("message_rules.js"),
    include_str!("step_observer.js"),
    "\n})()"
);

/// Disconnects every observer of the page and its frames, so a step that
/// is over leaves nothing running in the document.
pub const STOP_JS: &str = concat!(
    "(() => {\nconst DRAIN = false;\nconst STOP = true;\n",
    include_str!("message_rules.js"),
    include_str!("step_observer.js"),
    "\n})()"
);

/// The most flushes one look takes from the browser: a page that calls the
/// binding without end cannot hold the step in it.
pub const MAX_FLUSHES: usize = 200;

/// The binding a document flushes its record to when it goes
/// (`step_observer.js` names the same one).
pub const BINDING: &str = "__tcmSeenFlush";

/// `this` is a document. Whether the page shows `want` now: with `contains`
/// anywhere in its text, else as a whole line of it (one element's own
/// text). Collapsed white space, case kept. A frame that is on screen is
/// looked into. A field's value is not page text and is not read.
pub const ON_PAGE_NOW_JS: &str = r#"function(want, contains) {
  const norm = (s) => String(s || '').replace(/\s+/g, ' ').trim();
  const has = (doc) => {
    const text = (doc.body ? doc.body.innerText : '') || '';
    if (contains ? norm(text).includes(want) : text.split(/\r?\n/).some((l) => norm(l) === want)) return true;
    for (const f of doc.querySelectorAll('iframe, frame')) {
      const r = f.getBoundingClientRect();
      if (!f.checkVisibility({ visibilityProperty: true }) || r.width <= 0 || r.height <= 0) continue;
      let inner = null;
      try { inner = f.contentDocument; } catch (e) { inner = null; }
      if (inner && has(inner)) return true;
    }
    return false;
  };
  return has(this);
}"#;

/// What a step's page showed, bounded: at most `MAX_SEEN` of each, each at
/// most `MAX_SEEN_CHARS` characters.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Seen {
    /// Text the page showed: each text node added or changed, and the whole
    /// text of each element added.
    #[serde(default)]
    pub texts: Vec<String>,
    /// Texts of the elements `message_rules.js` calls messages (a toast, an
    /// alert, a field error).
    #[serde(default)]
    pub messages: Vec<String>,
    /// More was shown than is kept.
    #[serde(default)]
    pub truncated: bool,
}

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str) -> String {
    collapsed(text).chars().take(MAX_SEEN_CHARS).collect()
}

fn add_all(into: &mut Vec<String>, from: Vec<String>, truncated: &mut bool) {
    for text in from {
        let text = clip(&text);
        if text.is_empty() || into.contains(&text) {
            continue;
        }
        if into.len() >= MAX_SEEN {
            *truncated = true;
            continue;
        }
        into.push(text);
    }
}

/// Fold `b` into `a`: each entry collapsed and cut to `MAX_SEEN_CHARS`, one
/// of each text, and no more than `MAX_SEEN` of either kind (the rest set
/// `truncated`).
pub fn merge(a: &mut Seen, b: Seen) {
    a.truncated |= b.truncated;
    add_all(&mut a.texts, b.texts, &mut a.truncated);
    add_all(&mut a.messages, b.messages, &mut a.truncated);
}

/// Install the observer on the page now showing. A failure is logged and
/// ignored.
pub async fn arm<D: Driver>(d: &mut D) {
    if let Err(e) = page::eval_value(d, OBSERVER_JS).await {
        crate::applog::debug(format!("Auto Test could not arm the step observer: {e}"));
    }
}

/// What the observers hold, which they then forget. A page that cannot be
/// read, or answers in another shape, has shown nothing.
pub async fn read<D: Driver>(d: &mut D) -> Seen {
    match page::eval_value(d, READ_JS).await {
        Ok(v) => {
            let mut seen = Seen::default();
            merge(&mut seen, serde_json::from_value(v).unwrap_or_default());
            seen
        }
        Err(e) => {
            crate::applog::debug(format!("Auto Test could not read the step observer: {e}"));
            Seen::default()
        }
    }
}

/// A watched step: what it has shown (`seen`), the messages the page
/// already showed when it began (`baseline`, for `expect_no_message` to
/// tell new from old), and the script seeded into its new documents.
#[derive(Debug, Default)]
pub struct Watch {
    pub seen: Seen,
    pub baseline: Vec<PageMessage>,
    /// Each tab the step armed (by name), with the script it seeded there.
    tabs: Vec<(String, Option<String>)>,
}

/// Start of a step that holds an observing check. The binding and a script
/// for every new document are put in place (so a page that loads a document
/// mid-step has the observer from its first script, and tells the runner
/// what it showed as it goes), the page now showing is armed, and what it
/// showed before the step is dropped. A part that fails is logged and left
/// out: the observer then works from the runner's reads alone.
pub async fn begin<D: Driver>(d: &mut D) -> Watch {
    let mut watch = Watch::default();
    arm_tab(d, &mut watch).await;
    watch.baseline = read_page_messages(d).await.messages;
    watch
}

/// Put the watch in the tab now current, once: flushes left in its queue by
/// an earlier step are dropped first, then the binding and the seeded script
/// are added, the page is armed and what it showed before is forgotten.
async fn arm_tab<D: Driver>(d: &mut D, watch: &mut Watch) {
    let tab = d.tab_name();
    if watch.tabs.iter().any(|(t, _)| *t == tab) {
        return;
    }
    drain_flushed(d).await;
    if let Err(e) = d.call("Runtime.addBinding", json!({ "name": BINDING })).await {
        crate::applog::debug(format!("Auto Test could not add the step observer's binding: {e}"));
    }
    let script = match d.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": OBSERVER_JS })).await {
        Ok(r) => r["identifier"].as_str().map(str::to_string),
        Err(e) => {
            crate::applog::debug(format!("Auto Test could not seed the step observer: {e}"));
            None
        }
    };
    watch.tabs.push((tab, script));
    arm(d).await;
    read(d).await;
}

/// Throw away the flushes waiting in the current tab's queue.
async fn drain_flushed<D: Driver>(d: &mut D) {
    for _ in 0..MAX_FLUSHES {
        if d.wait_event("Runtime.bindingCalled", Duration::from_millis(1)).await.is_err() {
            break;
        }
    }
}

/// The step is over, however it ended: the seeded script and the binding are
/// taken away, and the observers of the page now showing are disconnected.
pub async fn end<D: Driver>(d: &mut D, watch: Watch) {
    // The tab the step is in closed by itself (a popup that closed). Moving
    // to another tab to clean it would clear that, and the next step would
    // run in the wrong tab instead of failing "there is no tab"; the driver
    // has no way to reach a tab without making it the current one. So
    // nothing is touched, and the gone tab stays as it is. What the step
    // seeded in its other tabs stays there, and is dropped when the browser
    // goes.
    if d.missing_tab().is_some() {
        return;
    }
    let home = d.tab_name();
    for (tab, script) in watch.tabs {
        // Each tab the step armed is cleaned where it is. One that has gone
        // since (a tab the step closed) has nothing left to clean.
        if d.tab_name() != tab && d.switch_tab(&tab).await.is_err() {
            continue;
        }
        if let Some(id) = script {
            let _ = d.call("Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": id })).await;
        }
        let _ = d.call("Runtime.removeBinding", json!({ "name": BINDING })).await;
        let _ = page::eval_value(d, STOP_JS).await;
        // A flush that arrived after the last look is nobody's now.
        drain_flushed(d).await;
    }
    if d.tab_name() != home {
        let _ = d.switch_tab(&home).await;
    }
}

/// What documents flushed on their way out, merged into `seen`.
async fn collect_flushed<D: Driver>(d: &mut D, seen: &mut Seen, cancel: Option<&AtomicBool>) {
    for _ in 0..MAX_FLUSHES {
        if stopped(cancel) {
            break;
        }
        let Ok(ev) = d.wait_event("Runtime.bindingCalled", Duration::from_millis(2)).await else { break };
        if ev.params["name"].as_str() != Some(BINDING) {
            continue;
        }
        if let Ok(flushed) = serde_json::from_str::<Seen>(ev.params["payload"].as_str().unwrap_or("")) {
            merge(seen, flushed);
        }
    }
}

/// Take what has been shown since the last look into `seen`: what the
/// documents flushed as they went, and what the page now showing holds. Then
/// arm again - a document the seeded script missed has no observer until this.
pub async fn observe<D: Driver>(d: &mut D, seen: &mut Seen, cancel: Option<&AtomicBool>) {
    collect_flushed(d, seen, cancel).await;
    let now = read(d).await;
    merge(seen, now);
    arm(d).await;
}

/// `observe` for a watched step, which first puts the watch in the tab now
/// current when the step has moved to one it has not armed.
pub async fn observe_watch<D: Driver>(d: &mut D, watch: &mut Watch, cancel: Option<&AtomicBool>) {
    arm_tab(d, watch).await;
    observe(d, &mut watch.seen, cancel).await;
}

/// Does this action (or one it holds) need the step watched?
pub fn needs_observer(action: &Action) -> bool {
    action.each().into_iter().any(|a| matches!(a, Action::ExpectTextSeen { .. } | Action::ExpectNoMessage { .. }))
}

/// Is `want` (collapsed) one of the texts the step showed: the whole of one,
/// or - with `contains` - a part of one?
fn seen_has(seen: &Seen, want: &str, contains: bool) -> bool {
    seen.texts.iter().any(|t| if contains { t.contains(want) } else { t == want })
}

/// Whether the page shows the text now: within `selector`'s one match when
/// it names one, else anywhere on the page.
async fn on_page_now<D: Driver>(d: &mut D, value: &str, want: &str, contains: bool, selector: Option<&Target>, timing: &Timing) -> bool {
    match selector {
        Some(target) => {
            let check = if contains { Check::ContainsText(value) } else { Check::Text(value) };
            let look = timing.poll_ms.max(1);
            expect::expect(d, target, check, look, look).await.ok
        }
        None => {
            let Ok(doc) = page::document(d).await else { return false };
            page::call_value(d, &doc, ON_PAGE_NOW_JS, &[json!(want), json!(contains)])
                .await
                .map(|v| v.as_bool().unwrap_or(false))
                .unwrap_or(false)
        }
    }
}

fn stopped(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::SeqCst))
}

/// A pause before the next look: a poll, or what is left of the budget.
async fn pause(deadline: Instant, poll_ms: u64) {
    let left = deadline.saturating_duration_since(Instant::now());
    tokio::time::sleep(left.min(Duration::from_millis(poll_ms.max(1)))).await;
}

/// `expect_text_seen`: the text was shown at some moment of the step, or is
/// on the page now. Looks until `timeout_ms` (the expect timeout when left
/// out) for it. `selector` narrows only the "on the page now" part: the
/// texts the step recorded are matched anywhere on the page, wherever they
/// were shown.
pub async fn expect_text_seen<D: Driver>(
    d: &mut D,
    action: &Action,
    seen: &mut Seen,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
) -> ActionOutcome {
    let Action::ExpectTextSeen { value, contains, selector, timeout_ms } = action else {
        return ActionOutcome::failed("this is not an expect_text_seen");
    };
    let want = collapsed(value);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.map(u64::from).unwrap_or(timing.expect_ms));
    loop {
        observe(d, seen, cancel).await;
        if seen_has(seen, &want, *contains) {
            return ActionOutcome::passed(format!("\"{value}\" was seen during the step"));
        }
        if on_page_now(d, value, &want, *contains, selector.as_ref(), timing).await {
            return ActionOutcome::passed(format!("\"{value}\" is on the page"));
        }
        if stopped(cancel) {
            return ActionOutcome::failed(crate::autorun::runner::AFTER_STOP);
        }
        if Instant::now() >= deadline {
            break;
        }
        pause(deadline, timing.poll_ms).await;
    }
    let more = if seen.truncated { " (the step showed more text than is kept, so it may have been missed)" } else { "" };
    ActionOutcome::failed(format!("\"{value}\" was not seen during the step{more}"))
}

/// The texts the step's page showed that the baseline did not already have,
/// counted the way `new_messages` counts.
fn unseen_before(baseline: &[PageMessage], texts: &[String]) -> Vec<String> {
    let mut fresh = Vec::new();
    let mut had: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for m in baseline {
        *had.entry(collapsed(&m.text)).or_insert(0) += 1;
    }
    for t in texts {
        if let Some(n) = had.get_mut(&collapsed(t)) {
            if *n > 0 {
                *n -= 1;
                continue;
            }
        }
        fresh.push(t.clone());
    }
    fresh
}

/// A message, redacted and cut for a failure to show.
fn shown(text: &str) -> String {
    crate::autorun::capture_redact::redact_text(text).chars().take(MAX_SHOWN_CHARS).collect()
}

/// `expect_no_message`: no message was shown during the step (what the
/// observer recorded, and what the step's own actions reported as new,
/// `said`), and none appears within `within_ms` after it.
pub async fn expect_no_message<D: Driver>(
    d: &mut D,
    action: &Action,
    seen: &mut Seen,
    baseline: &[PageMessage],
    said: &[String],
    timing: &Timing,
    cancel: Option<&AtomicBool>,
) -> ActionOutcome {
    let Action::ExpectNoMessage { within_ms } = action else {
        return ActionOutcome::failed("this is not an expect_no_message");
    };
    let within = within_ms.unwrap_or(NO_MESSAGE_MS).min(MAX_NO_MESSAGE_MS);
    let deadline = Instant::now() + Duration::from_millis(u64::from(within));
    loop {
        observe(d, seen, cancel).await;
        // A message shown by a style, class or hidden change leaves no
        // mutation to record: the page's own message read, against what it
        // showed when the step began, finds it.
        let now = new_messages(baseline, &read_page_messages(d).await.messages);
        // A message already showing when the step began is not new, even when
        // the page re-renders it (an UpdatePanel postback, a framework
        // re-render): both lists are counted against the baseline the way
        // `new_messages` counts. The trade-off: an identical message raised
        // again while the old one still shows is missed.
        let fresh_said = unseen_before(baseline, said);
        let fresh_seen = unseen_before(baseline, &seen.messages);
        let appeared = fresh_said
            .iter()
            .chain(fresh_seen.iter())
            .chain(now.iter().map(|m| &m.text))
            .find(|t| !t.trim().is_empty());
        if let Some(text) = appeared {
            return ActionOutcome::failed(format!("a message appeared: \"{}\"", shown(text)));
        }
        if stopped(cancel) {
            return ActionOutcome::failed(crate::autorun::runner::AFTER_STOP);
        }
        if Instant::now() >= deadline {
            break;
        }
        pause(deadline, timing.poll_ms).await;
    }
    ActionOutcome::passed("no message appeared during the step")
}
