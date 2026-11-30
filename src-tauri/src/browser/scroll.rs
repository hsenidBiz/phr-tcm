//! `scroll`: move the page, or a scrollable box on it, the way a person's
//! wheel does.
//!
//! Two forms. With `selector` the one element is brought to the middle of
//! the window, so a check on something far down a long page can then
//! see it. With `to` the page, or `within`'s one match, goes to its top or
//! its bottom: the usual way to reach a lazy-loaded list's last row. The
//! element is found and waited for exactly as a click's is
//! (`input::wait_ready`), so a missing, hidden or covered target fails with
//! a click's own words. A box with nothing to scroll is not a failure: the
//! page may simply be short.

use super::actions::{blocked, ActionOutcome};
use super::cdp::Driver;
use super::input;
use super::locator::Target;
use super::page;
use super::timing::Timing;
use serde_json::json;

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

/// Brings `selector`'s one match to the middle of the window.
pub async fn into_view<D: Driver>(d: &mut D, selector: &Target, timing: &Timing) -> ActionOutcome {
    let ready = match input::wait_ready(d, selector, false, timing).await {
        Ok(r) => r,
        Err(b) => return blocked(b),
    };
    match page::call_value(d, &ready.handle, INTO_VIEW_JS, &[]).await {
        Ok(_) => ActionOutcome::passed(format!("scrolled {} into view", selector.describe())),
        Err(e) => blocked(input::blame(e)),
    }
}

/// Takes `within`'s one match (the page when none) to its top or bottom.
pub async fn to_end<D: Driver>(d: &mut D, to: ScrollTo, within: Option<&Target>, timing: &Timing) -> ActionOutcome {
    let handle = match within {
        Some(target) => match input::wait_ready(d, target, false, timing).await {
            Ok(r) => r.handle,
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
