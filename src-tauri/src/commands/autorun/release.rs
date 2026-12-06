//! Telling the panes a session changed, and releasing a browser to the person or
//! for the assistant.

use crate::autorun::slots::SlotNo;
use super::*;

/// Tell the panes the supervised browser is gone (`AutorunSessionChanged`
/// with `opened: false`), so a Run Tests pane stops calling it its own.
/// Nothing to tell in the test binaries, which set up no window.
pub(crate) fn tell_panes_closed() {
    use tauri_specta::Event as _;
    if let Some(app) = DISCOVERY_EVENTS.get() {
        let _ = crate::events::AutorunSessionChanged { opened: false, account: None }.emit(app);
    }
}

/// `tell_panes_closed` for the browser of slot `n`: the panes show the main
/// browser only, so another slot's closing tells them nothing.
pub(crate) fn tell_panes_closed_in(n: SlotNo) {
    if n.is_main() {
        tell_panes_closed();
    }
}

/// Tell the panes of a change to the supervised browser (`changed`, when
/// there is one), as `tell_panes_closed` tells them it went. Nothing to tell
/// in the test binaries, which set up no window.
pub(crate) fn tell_panes(changed: Option<crate::events::AutorunSessionChanged>) {
    use tauri_specta::Event as _;
    if let (Some(app), Some(changed)) = (DISCOVERY_EVENTS.get(), changed) {
        let _ = changed.emit(app);
    }
}

/// `tell_panes` for the browser of slot `n`: only the main browser's changes
/// reach the panes.
pub(crate) fn tell_panes_in(n: SlotNo, changed: Option<crate::events::AutorunSessionChanged>) {
    if n.is_main() {
        tell_panes(changed);
    }
}

/// Tell the panes `event` of the browser of slot `n`, when it is the main
/// browser. The panes show the person's browser only, so an extra browser's
/// replay (it opening, signing in, stepping, closing) tells them nothing.
/// Every pane event of `replay_supervised` goes through this.
pub(super) fn emit_if_main<E: tauri_specta::Event + serde::Serialize + Clone>(n: SlotNo, app: &tauri::AppHandle, event: E) {
    if n.is_main() {
        let _ = event.emit(app);
    }
}

/// What Release says it did: whether it let a held Auto Test browser go
/// (`held`), how many other browsers of the app's own it found running
/// (`others`), and how many of those would not end (`left`).
pub fn released_sentence(held: bool, others: usize, left: usize) -> String {
    let closed = others.saturating_sub(left);
    let mut said = match (held, closed) {
        (false, 0) => "no Auto Test browser was held, and none of the app's own browsers was open - nothing to release".to_string(),
        (true, 0) => "the Auto Test browser is released and closed".to_string(),
        (false, n) => format!("no Auto Test browser was held; {n} of the app's own browsers {} closed", if n == 1 { "was" } else { "were" }),
        (true, n) => format!(
            "the Auto Test browser is released and closed, and {n} more of the app's own browsers {} closed",
            if n == 1 { "was" } else { "were" }
        ),
    };
    if left > 0 {
        said.push_str(&format!(
            "; {left} would not close yet, and Windows ends {} when the app exits",
            if left == 1 { "it" } else { "them" }
        ));
    }
    said
}

/// Release Auto Test browser on Auto Test's Setup card
/// (`release_autorun_browsers`). Asks no confirm, as Close browser and End
/// discovery ask none: it closes only browsers the app opened, and the map
/// keeps what a discovery saw.
#[tauri::command]
#[specta::specta]
pub async fn auto_run_release_browser() -> Result<String, String> {
    release_autorun_browsers().await
}

/// `/autorun-release`, the assistant's reset with `release`: the
/// repair for a broken browser, and the only call of the assistant's that
/// closes one. Only what is truly gone, or the assistant's own: a held
/// browser that has gone is let go (`forget_gone_browser`); a live
/// discovery is ended (the map and a mapping run's summary kept) and its
/// browser closed (`ai_bridge::end_discovery_closing`); a live browser the
/// assistant's replay opened is closed through its normal close; a live
/// browser the person opened is never closed - the answer asks for the
/// person. A replay going is never stopped: one going holds the lock, and
/// the answer says to wait.
pub async fn release_for_assistant(n: SlotNo) -> (u16, String) {
    if crate::autorun::replay_to::state(n).is_running() {
        return (409, crate::ai_bridge::replay_going_for_a_release(n));
    }
    crate::ai_bridge::stop_batch_in(n);
    let Ok(mut slot) = tokio::time::timeout(RELEASE_WAIT, session_slot(n).lock()).await else {
        return (409, BROWSER_BUSY.to_string());
    };
    let answer = release_in_for_assistant(&mut slot).await;
    publish_discovery_in(n, &slot);
    publish_overrides_in(n, &slot);
    if slot.is_none() {
        tell_panes_closed_in(n);
    }
    // Released: the assistant no longer has this browser, a person's left
    // open included.
    crate::commands::autorun_slots::unbind(n);
    crate::applog::info(format!("Auto Test: the assistant's release: {}", answer.1));
    answer
}

/// The assistant's release over `slot` (`release_for_assistant`), for any
/// held browser, a test's fake included.
pub async fn release_in_for_assistant<B: crate::ai_bridge::DiscoveryBrowser>(slot: &mut Option<B>) -> (u16, String) {
    match release_outcome_in(slot).await {
        ReleaseOutcome::AlreadyGone => (200, "the Auto Test browser had already closed; the app let it go, and none is held now".to_string()),
        ReleaseOutcome::NothingHeld => (200, "no Auto Test browser was held - nothing to release".to_string()),
        ReleaseOutcome::EndedDiscovery(status, said) => (status, said),
        ReleaseOutcome::ClosedAssistants => (200, RELEASED_YOURS.to_string()),
        ReleaseOutcome::PersonsKept => (409, PERSONS_BROWSER_OPEN.to_string()),
    }
}

/// What a release did to the browser in a slot. The assistant's release
/// says it in words written for the assistant (`release_in_for_assistant`);
/// the card's Release says it in its own (`release_slot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// The browser had gone; the app let it go.
    AlreadyGone,
    /// None was held.
    NothingHeld,
    /// A discovery was ended, its map kept, and its browser closed: the
    /// answer `end_discovery_closing` gave, for the assistant.
    EndedDiscovery(u16, String),
    /// A browser the assistant opened was closed.
    ClosedAssistants,
    /// The browser is the person's: it stays open.
    PersonsKept,
}

/// Lets go of the browser in `slot` as a release does, and says what it did.
pub async fn release_outcome_in<B: crate::ai_bridge::DiscoveryBrowser>(slot: &mut Option<B>) -> ReleaseOutcome {
    if crate::ai_bridge::forget_gone_browser(slot).await {
        return ReleaseOutcome::AlreadyGone;
    }
    let discovering = match slot.as_mut() {
        None => return ReleaseOutcome::NothingHeld,
        Some(b) => b.parts().discovery.is_some(),
    };
    if discovering {
        let (status, said) = crate::ai_bridge::end_discovery_closing(slot).await;
        return ReleaseOutcome::EndedDiscovery(status, said);
    }
    if slot.as_mut().is_some_and(|b| b.opened_by_assistant()) {
        crate::ai_bridge::close_browser_in(slot).await;
        return ReleaseOutcome::ClosedAssistants;
    }
    ReleaseOutcome::PersonsKept
}

/// Said by the assistant's release once it closed the browser its own
/// replay opened.
pub const RELEASED_YOURS: &str =
    "closed the Auto Test browser your replay left open; its account is free, and none is held now";

/// Said by the assistant's reset with no Auto Test browser held (or one that
/// had gone, now let go).
pub const NO_BROWSER_OPEN: &str = "No browser is open.";

/// Said by the assistant's reset while a replay holds the browser: a reset
/// never stops one.
pub const REPLAY_RUNNING_AT_RESET: &str = "A replay is running: try again when it has finished.";

/// Said by the assistant's reset when the browser no longer holds the
/// app's sign-in: the account and its cookies' print are forgotten. `why`
/// is `NotSignedIn::reason`, the words the app log uses; every reason is a
/// fixed sentence (at most a number of milliseconds), never an address, a
/// path, a cookie value or a password (`tests/suite/autorun_replay_to.rs`
/// goes through them all).
pub fn sign_in_gone_sentence(why: &str) -> String {
    format!("Reset, but the sign-in has gone ({why}): the next replay signs in again.")
}

/// Put before the reset's answer when it first ended the assistant's
/// discovery in that browser.
pub const DISCOVERY_ENDED_AT_RESET: &str = "Ended your discovery (what it mapped is kept).";

/// Said when the browser's lock did not come free within `RELEASE_WAIT`
/// for the assistant's reset.
pub(super) const BUSY_AT_RESET: &str = "the Auto Test browser is busy - call reset_autorun_browser again in a moment";

/// What the assistant's reset says once the browser is clean and still
/// signed in as `account`.
pub fn reset_sentence(account: &str) -> String {
    format!("Reset: other tabs closed, dialogs cleared, guard lifted, at the home page, still signed in as {account}.")
}
