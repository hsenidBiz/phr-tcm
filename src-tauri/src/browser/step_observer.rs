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
/// (a window that has one keeps it). Evaluates to `true`.
pub const OBSERVER_JS: &str =
    concat!("(() => {\nconst DRAIN = false;\n", include_str!("message_rules.js"), include_str!("step_observer.js"), "\n})()");

/// Hands over what every observer has recorded, and clears it:
/// `{ texts, messages, truncated }`. The message rule is
/// `page_messages`' own (`message_rules.js`).
pub const READ_JS: &str =
    concat!("(() => {\nconst DRAIN = true;\n", include_str!("message_rules.js"), include_str!("step_observer.js"), "\n})()");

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

/// Start of a step that holds an observing check: arm, and drop what the
/// page showed before the step began.
pub async fn begin<D: Driver>(d: &mut D) {
    arm(d).await;
    read(d).await;
}

/// Take what has been shown since the last look into `seen`, and arm again
/// - a page that loaded a new document has no observer until this.
pub async fn observe<D: Driver>(d: &mut D, seen: &mut Seen) {
    let now = read(d).await;
    merge(seen, now);
    arm(d).await;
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
/// out) for it.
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
        observe(d, seen).await;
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
        observe(d, seen).await;
        if let Some(text) = said.iter().chain(seen.messages.iter()).find(|t| !t.trim().is_empty()) {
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
