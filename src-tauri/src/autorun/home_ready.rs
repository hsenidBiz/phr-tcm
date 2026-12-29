//! The home page's late content (`SignInRecipe::home_ready`): waited for
//! before the first click of a trip that starts on the home page.
//!
//! Never a failure. The wait ends when something `shown` matches is visible,
//! when its time is up, or when a listed error message shows and none of the
//! recipe's loading indicators does (a home page that failed to load never
//! gets its content; a background call can raise the same message while the
//! content is still coming). A wait that ended is marked on the page, so one
//! page load is waited for once: opening a screen empties the same container
//! in the same document. Content that is already there costs one look.

use super::area_learning::TeachAt;
use super::nav::Home;
use crate::cache::keys;
use crate::browser::actions::shown_now;
use crate::browser::cdp::Driver;
use crate::browser::page;
use crate::browser::timing::Timing;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::time::Instant;

/// Left on a page whose content has been waited for, come or not.
const WAITED_SET_JS: &str = "window.__tcmHomeWaited = true";
const WAITED_JS: &str = "window.__tcmHomeWaited === true";
/// The least time between two looks while the content is not there.
const MIN_POLL_MS: u64 = 100;

/// `Err` means the run's Stop was set; the content being there or not is
/// never a failure.
pub struct Stopped;

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waited {
    /// The content is there.
    Came,
    /// Not waited for: no `home_ready`, a page already waited for, or a
    /// failed load.
    NotWaited,
    /// The time ran out.
    RanOut,
}

/// The longest a home page known to be slow is waited for.
pub const SLOW_WAIT: Duration = Duration::from_secs(3);

fn slow_key(at: &TeachAt) -> String {
    keys::home_slow(&at.root.to_string_lossy(), &at.org, &at.project)
}

/// Whether a trip of this environment and project arrived lately after a wait
/// for the home page's content that ran out.
pub(super) fn is_slow(at: &TeachAt) -> bool {
    crate::cache::session_fresh::<bool>(&slow_key(at), keys::HOME_SLOW_TTL).is_some()
}

pub(super) fn note_slow(at: &TeachAt) {
    crate::cache::session_put(&slow_key(at), true);
}

pub(super) fn forget_slow(at: &TeachAt) {
    crate::cache::forget(&slow_key(at));
}

/// Wait for the content of the home page the browser is on. A recipe with no
/// `home_ready` costs nothing. `cancel` is the run's Stop, heard at every
/// look. `after_switch` waits whatever the page was marked with: a switch of
/// sides empties the content again. `cap` shortens the recipe's wait.
pub async fn wait<D: Driver>(
    d: &mut D,
    home: &Home,
    timing: &Timing,
    cancel: Option<&AtomicBool>,
    after_switch: bool,
    cap: Option<Duration>,
) -> Result<Waited, Stopped> {
    let Some(ready) = &home.home_ready else { return Ok(Waited::NotWaited) };
    let stopped = || cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    let limit = Duration::from_millis(ready.within_ms.into());
    let limit = cap.map_or(limit, |c| limit.min(c));
    let poll = Duration::from_millis(timing.poll_ms.max(MIN_POLL_MS));
    let began = Instant::now();
    let mut first = true;
    let mut how = Waited::NotWaited;
    loop {
        if stopped() {
            return Err(Stopped);
        }
        if matches!(shown_now(d, &ready.shown).await, Ok(Some(true))) {
            how = Waited::Came;
            break;
        }
        if first && !after_switch && matches!(page::eval_value(d, WAITED_JS).await, Ok(v) if v.as_bool() == Some(true)) {
            return Ok(Waited::NotWaited);
        }
        first = false;
        let mut failed = None;
        for p in home.popups.iter().filter(|p| p.error) {
            if matches!(shown_now(d, &p.shown).await, Ok(Some(true))) {
                failed = Some(p.name.trim());
                break;
            }
        }
        if let Some(name) = failed {
            if !loading(d, home).await {
                crate::applog::info(format!("Auto Test: the {name} is showing, so the home page is not waited for"));
                break;
            }
        }
        if began.elapsed() >= limit {
            crate::applog::info(format!(
                "Auto Test: the home page's content was not there after {} s; the trip goes on",
                limit.as_secs()
            ));
            how = Waited::RanOut;
            break;
        }
        d.idle(poll.min(limit.saturating_sub(began.elapsed())).max(Duration::from_millis(1))).await;
    }
    let _ = page::eval_value(d, WAITED_SET_JS).await;
    Ok(how)
}

/// Is one of the recipe's loading indicators up?
async fn loading<D: Driver>(d: &mut D, home: &Home) -> bool {
    for l in &home.loaders {
        if matches!(shown_now(d, &l.shown).await, Ok(Some(true))) {
            return true;
        }
    }
    false
}
