//! The home page's late content (`SignInRecipe::home_ready`): waited for
//! before the first click of a trip that starts on the home page.
//!
//! Never a failure. The wait ends when something `shown` matches is visible,
//! when its time is up, or at once when a listed error message shows (a home
//! page that failed to load never gets its content). A wait that ended
//! without the content is marked on the page, so one page load is waited for
//! once. Content that is already there costs one look.

use super::nav::Home;
use crate::browser::actions::shown_now;
use crate::browser::cdp::Driver;
use crate::browser::page;
use crate::browser::timing::Timing;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::time::Instant;

/// Left on a page whose content was waited for and did not come.
const WAITED_SET_JS: &str = "window.__tcmHomeWaited = true";
const WAITED_JS: &str = "window.__tcmHomeWaited === true";
/// The least time between two looks while the content is not there.
const MIN_POLL_MS: u64 = 100;

/// `Err` means the run's Stop was set; the content being there or not is
/// never a failure.
pub struct Stopped;

/// Wait for the content of the home page the browser is on. A recipe with no
/// `home_ready` costs nothing. `cancel` is the run's Stop, heard at every
/// look.
pub async fn wait<D: Driver>(d: &mut D, home: &Home, timing: &Timing, cancel: Option<&AtomicBool>) -> Result<(), Stopped> {
    let Some(ready) = &home.home_ready else { return Ok(()) };
    let stopped = || cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    let limit = Duration::from_millis(ready.within_ms.into());
    let poll = Duration::from_millis(timing.poll_ms.max(MIN_POLL_MS));
    let began = Instant::now();
    let mut first = true;
    loop {
        if stopped() {
            return Err(Stopped);
        }
        if matches!(shown_now(d, &ready.shown).await, Ok(Some(true))) {
            return Ok(());
        }
        if first && matches!(page::eval_value(d, WAITED_JS).await, Ok(v) if v.as_bool() == Some(true)) {
            return Ok(());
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
            crate::applog::info(format!("Auto Test: the {name} is showing, so the home page is not waited for"));
            break;
        }
        if began.elapsed() >= limit {
            crate::applog::info(format!(
                "Auto Test: the home page's content was not there after {} s; the trip goes on",
                limit.as_secs()
            ));
            break;
        }
        d.idle(poll.min(limit.saturating_sub(began.elapsed())).max(Duration::from_millis(1))).await;
    }
    let _ = page::eval_value(d, WAITED_SET_JS).await;
    Ok(())
}
