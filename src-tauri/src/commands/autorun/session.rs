//! The Auto Test browser sessions: one lock per slot, the `Session` they hold, and the
//! per-slot overrides and use counts published from them, and the imported capture sets
//! (with the lock that keeps one import at a time).

use crate::autorun::slots::{SlotNo, EXTRA_CAP, SLOT_COUNT};
use crate::autorun::store;
use crate::browser::cdp::Cdp;
use crate::browser::launch::{Browser, LaunchedBrowser};
use std::path::PathBuf;
use super::*;

/// The one live session. A second Open replaces the first, so a stray
/// browser can never leave the screen permanently stuck.
pub(super) static SESSION: tokio::sync::Mutex<Option<Session>> = tokio::sync::Mutex::const_new(None);

/// The browsers beside the main one, slot 1 first. Each is its own lock:
/// no path holds two slots' locks at once. The rule for the few that must
/// (Release all, the app's exit and the environment save and switch) is to
/// lock them in slot order, 0, 1, 2, once extra browsers can open.
static EXTRA_SESSIONS: [tokio::sync::Mutex<Option<Session>>; EXTRA_CAP] =
    [const { tokio::sync::Mutex::const_new(None) }; EXTRA_CAP];

/// Slot `n`'s session lock: the main slot is `SESSION`, the person's.
pub(crate) fn session_slot(n: SlotNo) -> &'static tokio::sync::Mutex<Option<Session>> {
    if n.is_main() {
        &SESSION
    } else {
        &EXTRA_SESSIONS[n.index() - 1]
    }
}

/// The ten-minute cap on a discovery's recording: a timer for the recording
/// that started at `started_ms` in slot `n`. It sleeps, then looks
/// (`ai_bridge::cap_step_in`): due is read off the monotonic clock, and a
/// recording that is not this one (it ended, or a newer one began) is left
/// alone.
pub(crate) fn spawn_recording_cap(n: SlotNo, started_ms: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(crate::autorun::recordings::CAP).await;
        loop {
            let mut slot = session_slot(n).lock().await;
            match crate::ai_bridge::cap_step_in(&mut slot, started_ms).await {
                crate::ai_bridge::CapStep::Done => break,
                crate::ai_bridge::CapStep::Wait(left) => {
                    drop(slot);
                    tokio::time::sleep(left).await;
                }
            }
        }
    });
}

/// Serialises a change to the imported capture sets (an import), so two
/// imports at once cannot both pass the five-set cap or lose each other's
/// set. Coordination only: the sets themselves live in the Rust cache.
static IMPORTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The capture sets the assistant imported from HAR files
/// (`autorun_har`'s import), by name: read-only, never replayed into a
/// browser. Kept in the Rust cache's memory-only tier
/// (`cache::keys::imported_captures`), not in the session, so a set is read
/// with no browser open; the cache drops them when a different account
/// signs in, and `forget_imported_captures` when the person signs in or out
/// of TCM, so another account never reads them. A copy: each set is shared,
/// so this copies names and pointers, not requests.
pub fn imported_captures() -> crate::autorun::capture_tools::ImportedSets {
    crate::cache::session_fresh(&crate::cache::keys::imported_captures(), crate::cache::keys::IMPORTED_CAPTURES_TTL)
        .unwrap_or_default()
}

/// Change the imported capture sets with `f` (`capture_tools::store_import`),
/// one change at a time (`IMPORTING`); kept, and its time renewed, only
/// when `f` answers 200.
pub fn change_imported_captures(
    f: impl FnOnce(&mut crate::autorun::capture_tools::ImportedSets) -> (u16, String),
) -> (u16, String) {
    let _one_at_a_time = IMPORTING.lock().unwrap_or_else(|e| e.into_inner());
    let mut sets = imported_captures();
    let answer = f(&mut sets);
    if answer.0 == 200 {
        crate::cache::session_put(&crate::cache::keys::imported_captures(), sets);
    }
    answer
}

/// Forget every imported capture set: the TCM account signed in or out.
pub fn forget_imported_captures() {
    let _one_at_a_time = IMPORTING.lock().unwrap_or_else(|e| e.into_inner());
    crate::cache::forget(&crate::cache::keys::imported_captures());
}

pub(crate) struct Session {
    pub(crate) browser: LaunchedBrowser,
    /// Which browser it is, Edge or Chrome: a discovery that names the other
    /// one opens that one rather than take this over.
    pub(crate) kind: Browser,
    pub(crate) cdp: Cdp,
    /// The account last signed in as, in THIS browser. `None` until a
    /// sign-in succeeds. Written on every sign-in; nothing reads it yet -
    /// unattended replay (a later phase) is what will.
    pub(crate) account: Option<String>,
    /// The account this browser holds (`autorun::lease`), from a sign-in
    /// (one that failed too) until it signs in as another account. It goes with the
    /// session: closing the browser, a second Open replacing it, or the
    /// app exiting all drop it.
    pub(crate) lease: crate::autorun::lease::Held,
    /// The case whose no-save guard this browser holds, if any
    /// (`guard_for_case`).
    pub(crate) guarded_case: Option<i32>,
    /// Who the save guard on this browser belongs to (`GuardOwner`), and so
    /// how long it lasts; `None` while nothing guards it. Cleared with the
    /// guard (`lift_guard_of`), and gone with the browser.
    pub(crate) guard_owner: Option<GuardOwner>,
    /// The Auto Test folder whose `downloads/supervised` this browser saves
    /// into, emptied once it closes. `None` when downloads could not be
    /// switched on.
    pub(crate) downloads_root: Option<PathBuf>,
    /// The case this browser's tabs belong to (`runner::tabs_for_case`):
    /// a step of another case closes every tab but `main` first.
    pub(crate) tabs_case: Option<i32>,
    /// The discovery under way in this browser, if any: what the page
    /// routes record is filed under its area and stamps that area explored.
    pub(crate) discovery: Option<DiscoveryState>,
    /// Who opened this browser (`OpenedBy`): the assistant's release and
    /// its discovery close only one the assistant opened.
    pub(crate) opened_by: OpenedBy,
    /// Where the assistant's last replay in this browser left it, while
    /// nothing has used the browser since (`replay_to::ReplayStand`): its
    /// next replay of that case carries on from there. Any other use - a
    /// step, a try, a sign-in, a start or another replay - clears it.
    pub(crate) replay_stand: Option<crate::autorun::replay_to::ReplayStand>,
    /// The case a watched step-by-step run is on in this browser
    /// (`auto_run_step`): its script is not deleted until the run ends
    /// (`release_stepped_run`), another case is stepped, or the browser
    /// closes.
    pub(crate) stepping: Option<store::Replaying>,
    /// A watched run's last action that changed the page, carried from one
    /// step to the next (`runner::Noted`), so a failing step can name what
    /// the page answered the step before. Begun afresh at a case's first
    /// step, or a step of another case.
    pub(crate) noted: crate::autorun::runner::Noted,
    /// The test headers and cookies the assistant set in this browser
    /// (`autorun::overrides`): named in every try, discovery and replay
    /// answer while any are in place, taken away by the assistant's reset
    /// (`reset_in_for_assistant`), its clear of the cookies, or the person
    /// taking the browser (`Session::make_persons`), and gone with the
    /// browser.
    pub(crate) overrides: crate::autorun::overrides::Overrides,
    /// Which slot holds this browser (`session_slot`): the downloads folder
    /// it saves into, and the use count, overrides and discovery flag its
    /// changes are published to, are this slot's.
    pub(crate) slot: SlotNo,
}

impl Session {
    /// The browser is used by something other than a watched step or the
    /// replay that left it: no replay carries on from where it stood, and
    /// the watched run's last page change (`noted`) is no longer the page's
    /// - a later step names nothing that happened before this use.
    pub(crate) fn used_otherwise(&mut self) {
        self.replay_stand = None;
        self.noted.forget(&self.cdp);
    }

    /// The person takes this browser (their step, start, sign-in or
    /// replay): whatever the assistant changed for testing is taken away
    /// first (`overrides::take_for_person`), and then it is theirs from now
    /// on. When the changes would not go, `Err(TEST_CHANGES_STUCK)`: the
    /// person's action is refused, never run with them in place, and the
    /// browser keeps its mark.
    pub(crate) async fn make_persons(&mut self) -> Result<(), String> {
        let taken = crate::autorun::overrides::take_for_person(&mut self.cdp, &mut self.overrides).await;
        show_overrides_in(self.slot, &self.overrides);
        taken?;
        self.opened_by = OpenedBy::Person;
        // No assistant has this browser any more.
        crate::commands::autorun_slots::unbind(self.slot);
        Ok(())
    }
}

/// What each slot's browser's overrides are now, as last published
/// (`publish_overrides_in`): what the assistant's replay answer names, read
/// once the replay has let the browser go. Cleared when the browser closes.
static OVERRIDES_SHOWN: [std::sync::Mutex<crate::autorun::overrides::Overrides>; SLOT_COUNT] =
    [const { std::sync::Mutex::new(crate::autorun::overrides::Overrides::new()) }; SLOT_COUNT];

/// Publish `o` as the main browser's overrides (`overrides_now`).
/// Called under the session lock, after anything that changed them.
pub fn show_overrides(o: &crate::autorun::overrides::Overrides) {
    show_overrides_in(SlotNo::MAIN, o);
}

/// Publish `o` as slot `n`'s browser's overrides (`overrides_now_in`).
/// Called under that slot's session lock, after anything that changed them.
pub fn show_overrides_in(n: SlotNo, o: &crate::autorun::overrides::Overrides) {
    *OVERRIDES_SHOWN[n.index()].lock().unwrap_or_else(|e| e.into_inner()) = o.clone();
}

/// Publish the overrides of the browser `slot` holds (none without one) as
/// slot `n`'s, after anything that may have changed them.
pub(crate) fn publish_overrides_in(n: SlotNo, slot: &Option<Session>) {
    match slot.as_ref() {
        Some(s) => show_overrides_in(n, &s.overrides),
        None => show_overrides_in(n, &crate::autorun::overrides::Overrides::new()),
    }
}

/// The overrides of the browser `slot` holds, read under its lock: what a
/// try, discovery or replay answer names the moment it finishes.
pub(crate) fn overrides_of(slot: &Option<Session>) -> crate::autorun::overrides::Overrides {
    slot.as_ref().map(|s| s.overrides.clone()).unwrap_or_default()
}

/// The main browser's overrides as last published
/// (`publish_overrides_in`).
pub fn overrides_now() -> crate::autorun::overrides::Overrides {
    overrides_now_in(SlotNo::MAIN)
}

/// Slot `n`'s browser's overrides as last published
/// (`publish_overrides_in`).
pub fn overrides_now_in(n: SlotNo) -> crate::autorun::overrides::Overrides {
    OVERRIDES_SHOWN[n.index()].lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// How many times each slot's browser has been used for anything but
/// a page read since the app started: a step, a try, a sign-in, a watched
/// start, a setup making way, a replay, or a browser opened or closed. An
/// assistant's replay answer nobody took is handed over only while its
/// slot's count has not moved since it ended
/// (`ai_bridge::autorun_replay_with`).
static SESSION_USES: [std::sync::atomic::AtomicU64; SLOT_COUNT] =
    [const { std::sync::atomic::AtomicU64::new(0) }; SLOT_COUNT];

/// The main browser was used (`SESSION_USES`).
pub fn note_session_use() {
    note_session_use_in(SlotNo::MAIN);
}

/// Slot `n`'s browser was used (`SESSION_USES`).
pub fn note_session_use_in(n: SlotNo) {
    SESSION_USES[n.index()].fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// How many times the main browser has been used (`SESSION_USES`).
pub fn session_uses() -> u64 {
    session_uses_in(SlotNo::MAIN)
}

/// How many times slot `n`'s browser has been used (`SESSION_USES`).
pub fn session_uses_in(n: SlotNo) -> u64 {
    SESSION_USES[n.index()].load(std::sync::atomic::Ordering::SeqCst)
}
