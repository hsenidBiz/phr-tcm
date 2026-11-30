//! `scroll`: move the page, or a scrollable box on it, the way a person's
//! wheel does.
//!
//! Two forms. With `selector` the one element is brought to the middle of
//! the window, so a check on something far down a long page can then
//! see it. With `to` the page, or `within`'s one match, goes to its top or
//! its bottom: the usual way to reach a lazy-loaded list's last row. The
//! element is found and waited for exactly as a click's is
//! (`input::wait_ready`), so a missing, hidden or covered target fails with
//! a click's own words. Only finding is shared with a click: scrolling
//! touches nothing, so a disabled or covered element is scrolled to all the
//! same - revealing it is the point. A box with nothing to scroll is not a
//! failure: the page may simply be short.

use super::actions::{blocked, ActionOutcome};
use super::cdp::{browser_silent, CdpError, Driver};
use super::input::{self, Blocked};
use super::locator::{resolve_explained, Target};
use super::page::{self, Handle};
use super::timing::Timing;
use serde_json::json;
use std::time::{Duration, Instant};

/// Where `scroll` with no `selector` goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ScrollTo {
    Top,
    Bottom,
}

impl ScrollTo {
    pub fn word(self) -> &'static str {
        match self {
            ScrollTo::Top => "top",
            ScrollTo::Bottom => "bottom",
        }
    }
}

/// Said when `scroll` has neither or both of `selector` and `to`.
pub const NEEDS_ONE: &str = "scroll takes exactly one of selector (an element to bring into view) or to (top or bottom)";

/// Said when `within` is given without `to`.
pub const WITHIN_NEEDS_TO: &str = "scroll within goes with to (top or bottom), not with selector";

/// Said when what was asked for cannot move.
pub const NOTHING_TO_SCROLL: &str = "nothing to scroll";

/// `this` is the element: to the middle of the window, held where it is
/// across.
pub const INTO_VIEW_JS: &str =
    "function() { this.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' }); return true; }";

/// `this` is a document or an element; `bottom` says which end. The page's
/// own scroller stands in for `body` and `html`. Returns whether there was
/// anything to scroll.
pub const SCROLL_TO_JS: &str = r#"function(bottom) {
  const doc = this.nodeType === 9 ? this : this.ownerDocument;
  let el = this.nodeType === 9 ? (doc.scrollingElement || doc.documentElement) : this;
  if (el === doc.body || el === doc.documentElement) el = doc.scrollingElement || el;
  if (el.scrollHeight - el.clientHeight <= 1) return false;
  el.scrollTo({ top: bottom ? el.scrollHeight : 0, behavior: 'instant' });
  return true;
}"#;

/// `target`'s one match, waited for as a click waits for its element (the
/// same sentences when there is none or several), but asking nothing else of
/// it: not enabled, not uncovered, not still.
async fn find_one<D: Driver>(d: &mut D, target: &Target, timing: &Timing) -> Result<Handle, Blocked> {
    let deadline = Instant::now() + Duration::from_millis(timing.action_ms);
    d.set_deadline(Some(deadline));
    let out = look_for_one(d, target, timing, deadline).await;
    d.set_deadline(None);
    out
}

async fn look_for_one<D: Driver>(d: &mut D, target: &Target, timing: &Timing, deadline: Instant) -> Result<Handle, Blocked> {
    let mut looked = false;
    let mut last = input::STILL_LOOKING.to_string();
    loop {
        page::release(d).await;
        match resolve_explained(d, target).await {
            Ok(found) => {
                looked = true;
                match found.handles.len() {
                    0 => last = found.unreachable_frame.unwrap_or_else(|| input::NOT_FOUND.to_string()),
                    1 => return Ok(found.handles.into_iter().next().expect("one")),
                    _ if target.is_legacy() => return Ok(found.handles.into_iter().next().expect("some")),
                    n => last = input::matched_many(n),
                }
            }
            Err(e) if e.is_transient() => {
                looked = true;
                last = e.to_string();
            }
            Err(CdpError::Timeout { .. }) => {}
            Err(e) => return Err(Blocked::Harness(e.to_string())),
        }
        if Instant::now() >= deadline {
            return Err(if looked {
                Blocked::Page(format!("waited {}ms: {} {}", timing.action_ms, target.describe(), last))
            } else {
                Blocked::Harness(browser_silent(timing.action_ms, &target.describe()))
            });
        }
        d.idle(Duration::from_millis(timing.poll_ms)).await;
    }
}

/// Brings `selector`'s one match to the middle of the window.
pub async fn into_view<D: Driver>(d: &mut D, selector: &Target, timing: &Timing) -> ActionOutcome {
    let handle = match find_one(d, selector, timing).await {
        Ok(h) => h,
        Err(b) => return blocked(b),
    };
    match page::call_value(d, &handle, INTO_VIEW_JS, &[]).await {
        Ok(_) => ActionOutcome::passed(format!("scrolled {} into view", selector.describe())),
        Err(e) => blocked(input::blame(e)),
    }
}

/// Takes `within`'s one match (the page when none) to its top or bottom.
pub async fn to_end<D: Driver>(d: &mut D, to: ScrollTo, within: Option<&Target>, timing: &Timing) -> ActionOutcome {
    let handle = match within {
        Some(target) => match find_one(d, target, timing).await {
            Ok(h) => h,
            Err(b) => return blocked(b),
        },
        None => match page::document(d).await {
            Ok(h) => h,
            Err(e) => return blocked(input::blame(e)),
        },
    };
    match page::call_value(d, &handle, SCROLL_TO_JS, &[json!(to == ScrollTo::Bottom)]).await {
        Ok(moved) if moved.as_bool() == Some(false) => ActionOutcome::passed(NOTHING_TO_SCROLL),
        Ok(_) => {
            let of = within.map_or_else(|| "the page".to_string(), Target::describe);
            ActionOutcome::passed(format!("scrolled to the {} of {of}", to.word()))
        }
        Err(e) => blocked(input::blame(e)),
    }
}
